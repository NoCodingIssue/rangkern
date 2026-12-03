use super::{
    Info,
    Problem::{self, *},
};

const MAX_READ: u32 = 64 * 1024;
const MAX_BOXES: u32 = 4096;
const MAX_TRACKS: usize = 32;
const BRANDS: &[&str] = &[
    "isom", "iso2", "iso3", "iso4", "iso5", "iso6", "mp41", "mp42", "avc1", "M4A ", "M4V ",
];

type Kind = [u8; 4];

struct Span {
    kind: Kind,
    payload: u64,
    end: u64,
}

#[derive(Clone, Copy)]
enum Level {
    File,
    Movie,
    Track,
    Media,
}

#[derive(Default)]
struct Tracks {
    ids: [u32; MAX_TRACKS],
    count: usize,
    video: u8,
    audio: u8,
}

struct Timing {
    scale: u32,
    ticks: Option<u64>,
}

pub(super) fn inspect(
    size: u64,
    read: impl FnMut(u64, &mut [u8]) -> Result<(), Problem>,
) -> Result<Info, Problem> {
    let mut reader = Reader {
        read,
        bytes: 0,
        boxes: 0,
    };
    let mut cursor = 0;
    let mut brand = None;
    let mut movie = None;
    let mut mdat = false;
    while let Some(span) = reader.next(&mut cursor, size, Level::File)? {
        match &span.kind {
            b"ftyp" => once(&mut brand, || reader.brand(&span))?,
            b"moov" => once(&mut movie, || reader.movie(&span))?,
            b"mdat" => mdat = true,
            _ => {}
        }
    }
    let major_brand = brand.ok_or(MissingBox)?;
    let (timing, tracks) = movie.ok_or(MissingBox)?;
    if !mdat {
        return Err(MissingBox);
    }
    let milliseconds = timing
        .ticks
        .and_then(|ticks| u64::try_from(u128::from(ticks) * 1000 / u128::from(timing.scale)).ok());
    Ok(Info {
        profile: "mp4_non_fragmented_headers",
        file_bytes: size,
        major_brand,
        movie_timescale: timing.scale,
        movie_duration_ticks: timing.ticks,
        movie_duration_ms: milliseconds,
        tracks: tracks.count as u8,
        video_tracks: tracks.video,
        audio_tracks: tracks.audio,
        other_tracks: tracks.count as u8 - tracks.video - tracks.audio,
        metadata_bytes_read: reader.bytes,
    })
}

struct Reader<F> {
    read: F,
    bytes: u32,
    boxes: u32,
}

impl<F: FnMut(u64, &mut [u8]) -> Result<(), Problem>> Reader<F> {
    fn at<const N: usize>(&mut self, offset: u64, end: u64) -> Result<[u8; N], Problem> {
        if offset.checked_add(N as u64).is_none_or(|next| next > end) {
            return Err(InvalidBox);
        }
        self.bytes = self
            .bytes
            .checked_add(N as u32)
            .filter(|&sum| sum <= MAX_READ)
            .ok_or(ReadLimit)?;
        let mut bytes = [0; N];
        (self.read)(offset, &mut bytes)?;
        Ok(bytes)
    }

    fn next(
        &mut self,
        cursor: &mut u64,
        parent_end: u64,
        level: Level,
    ) -> Result<Option<Span>, Problem> {
        let start = *cursor;
        if start == parent_end {
            return Ok(None);
        }
        if self.boxes == MAX_BOXES {
            return Err(BoxLimit);
        }
        self.boxes += 1;
        let head = self.at::<8>(start, parent_end)?;
        let kind = head[4..].try_into().expect("four-byte type");
        let mut header = 8;
        let size = match be32(&head[..4]) {
            0 if matches!(level, Level::File) && &kind == b"mdat" => {
                parent_end.checked_sub(start).ok_or(InvalidBox)?
            }
            0 => return Err(InvalidBox),
            1 => {
                header = 16;
                u64::from_be_bytes(self.at(start.checked_add(8).ok_or(InvalidBox)?, parent_end)?)
            }
            n => u64::from(n),
        };
        if &kind == b"uuid" {
            header += 16;
        }
        let end = start
            .checked_add(size)
            .filter(|&end| end <= parent_end)
            .ok_or(InvalidBox)?;
        if size < header {
            return Err(InvalidBox);
        }
        check_location(&kind, level)?;
        *cursor = end;
        Ok(Some(Span {
            kind,
            payload: start.checked_add(header).ok_or(InvalidBox)?,
            end,
        }))
    }

    fn brand(&mut self, span: &Span) -> Result<&'static str, Problem> {
        let len = span.end - span.payload;
        if len < 8 || !len.is_multiple_of(4) {
            return Err(InvalidBox);
        }
        let prefix = self.at::<8>(span.payload, span.end)?;
        BRANDS
            .iter()
            .copied()
            .find(|brand| brand.as_bytes() == &prefix[..4])
            .ok_or(UnsupportedBrand)
    }

    fn movie(&mut self, span: &Span) -> Result<(Timing, Tracks), Problem> {
        let mut cursor = span.payload;
        let mut timing = None;
        let mut tracks = Tracks::default();
        while let Some(child) = self.next(&mut cursor, span.end, Level::Movie)? {
            match &child.kind {
                b"mvhd" => once(&mut timing, || self.timing(&child, [100, 112]))?,
                b"trak" => {
                    if tracks.count == MAX_TRACKS {
                        return Err(TrackLimit);
                    }
                    let (id, handler) = self.track(&child)?;
                    if tracks.ids[..tracks.count].contains(&id) {
                        return Err(InvalidTrack);
                    }
                    tracks.ids[tracks.count] = id;
                    tracks.count += 1;
                    match &handler {
                        b"vide" => tracks.video += 1,
                        b"soun" => tracks.audio += 1,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if tracks.count == 0 {
            return Err(MissingBox);
        }
        Ok((timing.ok_or(MissingBox)?, tracks))
    }

    fn track(&mut self, span: &Span) -> Result<(u32, Kind), Problem> {
        let mut cursor = span.payload;
        let mut id = None;
        let mut handler = None;
        while let Some(child) = self.next(&mut cursor, span.end, Level::Track)? {
            match &child.kind {
                b"tkhd" => once(&mut id, || {
                    let (offset, _) = self.timed_field(&child, [84, 96], 15)?;
                    let id = u32::from_be_bytes(self.at(offset, child.end)?);
                    if id == 0 { Err(InvalidTrack) } else { Ok(id) }
                })?,
                b"mdia" => once(&mut handler, || self.handler(&child))?,
                _ => {}
            }
        }
        Ok((id.ok_or(MissingBox)?, handler.ok_or(MissingBox)?))
    }

    fn handler(&mut self, span: &Span) -> Result<Kind, Problem> {
        let mut cursor = span.payload;
        let mut timing = None;
        let mut handler = None;
        while let Some(child) = self.next(&mut cursor, span.end, Level::Media)? {
            match &child.kind {
                b"mdhd" => once(&mut timing, || self.timing(&child, [24, 36]))?,
                b"hdlr" => once(&mut handler, || {
                    if child.end - child.payload < 24 {
                        return Err(InvalidBox);
                    }
                    if self.full_box(&child, 0)? != 0 {
                        return Err(UnsupportedVersion);
                    }
                    let offset = child.payload.checked_add(8).ok_or(InvalidBox)?;
                    let value = self.at::<4>(offset, child.end)?;
                    if value == [0; 4] {
                        Err(InvalidTrack)
                    } else {
                        Ok(value)
                    }
                })?,
                _ => {}
            }
        }
        timing.ok_or(MissingBox)?;
        handler.ok_or(MissingBox)
    }

    fn full_box(&mut self, span: &Span, flags: u32) -> Result<u8, Problem> {
        let header = self.at::<4>(span.payload, span.end)?;
        if u32::from_be_bytes(header) & 0x00ff_ffff & !flags != 0 {
            return Err(InvalidBox);
        }
        Ok(header[0])
    }

    fn timed_field(
        &mut self,
        span: &Span,
        lengths: [u64; 2],
        flags: u32,
    ) -> Result<(u64, u8), Problem> {
        let version = self.full_box(span, flags)?;
        let (offset, expected) = match version {
            0 => (12, lengths[0]),
            1 => (20, lengths[1]),
            _ => return Err(UnsupportedVersion),
        };
        if span.end - span.payload != expected {
            return Err(InvalidBox);
        }
        Ok((span.payload.checked_add(offset).ok_or(InvalidBox)?, version))
    }

    fn timing(&mut self, span: &Span, lengths: [u64; 2]) -> Result<Timing, Problem> {
        let (offset, version) = self.timed_field(span, lengths, 0)?;
        let (scale, ticks) = if version == 0 {
            let bytes = self.at::<8>(offset, span.end)?;
            let ticks = be32(&bytes[4..]);
            (
                be32(&bytes[..4]),
                (ticks != u32::MAX).then_some(u64::from(ticks)),
            )
        } else {
            let bytes = self.at::<12>(offset, span.end)?;
            let ticks = u64::from_be_bytes(bytes[4..].try_into().expect("eight-byte timing field"));
            (be32(&bytes[..4]), (ticks != u64::MAX).then_some(ticks))
        };
        if scale == 0 {
            return Err(InvalidTimescale);
        }
        Ok(Timing { scale, ticks })
    }
}

fn check_location(kind: &Kind, level: Level) -> Result<(), Problem> {
    match kind {
        b"moof" | b"mvex" => return Err(Fragmented),
        b"cmov" | b"rmra" | b"rmda" | b"pssh" | b"sinf" => return Err(UnsupportedLayout),
        b"ftyp" | b"moov" | b"mdat" if !matches!(level, Level::File) => return Err(InvalidBox),
        b"mvhd" | b"trak" if !matches!(level, Level::Movie) => return Err(InvalidBox),
        b"tkhd" | b"mdia" if !matches!(level, Level::Track) => return Err(InvalidBox),
        b"mdhd" | b"hdlr" if !matches!(level, Level::Media) => return Err(InvalidBox),
        _ => {}
    }
    Ok(())
}

fn once<T>(slot: &mut Option<T>, read: impl FnOnce() -> Result<T, Problem>) -> Result<(), Problem> {
    if slot.is_some() {
        return Err(DuplicateBox);
    }
    *slot = Some(read()?);
    Ok(())
}

fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes.try_into().expect("four-byte field"))
}

#[cfg(test)]
mod tests;
