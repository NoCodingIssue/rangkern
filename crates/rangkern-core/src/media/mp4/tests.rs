use super::*;

fn atom(kind: &Kind, payload: &[u8]) -> Vec<u8> {
    [
        (8 + payload.len() as u32).to_be_bytes().as_slice(),
        kind,
        payload,
    ]
    .concat()
}

fn extended(kind: &Kind, payload: &[u8]) -> Vec<u8> {
    [
        1u32.to_be_bytes().as_slice(),
        kind,
        &(16 + payload.len() as u64).to_be_bytes(),
        payload,
    ]
    .concat()
}

fn timed(version: u8, length: usize, scale: u32, duration: u64) -> Vec<u8> {
    let mut bytes = vec![0; length];
    bytes[0] = version;
    if version == 0 {
        bytes[12..16].copy_from_slice(&scale.to_be_bytes());
        bytes[16..20].copy_from_slice(&(duration as u32).to_be_bytes());
    } else {
        bytes[20..24].copy_from_slice(&scale.to_be_bytes());
        bytes[24..32].copy_from_slice(&duration.to_be_bytes());
    }
    bytes
}

fn track(version: u8, id: u32, handler: &Kind) -> Vec<u8> {
    let v1 = version == 1;
    let tkhd = timed(version, if v1 { 96 } else { 84 }, id, 0);
    let mdhd = timed(version, if v1 { 36 } else { 24 }, 48000, 1500);
    let mut hdlr = [0; 24];
    hdlr[8..12].copy_from_slice(handler);
    atom(
        b"trak",
        &[
            atom(b"tkhd", &tkhd),
            atom(
                b"mdia",
                &[atom(b"mdhd", &mdhd), atom(b"hdlr", &hdlr)].concat(),
            ),
        ]
        .concat(),
    )
}

fn movie(version: u8, scale: u32, duration: u64, tracks: &[Vec<u8>]) -> Vec<u8> {
    let bytes = timed(
        version,
        if version == 0 { 100 } else { 112 },
        scale,
        duration,
    );
    let mut children = atom(b"mvhd", &bytes);
    children.extend(tracks.iter().flatten());
    atom(b"moov", &children)
}

fn ftyp() -> Vec<u8> {
    atom(b"ftyp", b"isom\0\0\0\0mp42")
}

fn standard() -> Vec<u8> {
    [
        ftyp(),
        movie(0, 1000, 1250, &[track(0, 1, b"vide")]),
        atom(b"mdat", &[0; 40]),
    ]
    .concat()
}

fn parse(data: &[u8]) -> Result<Info, Problem> {
    let mut calls = 0;
    let report = inspect(data.len() as u64, |offset, into| {
        let offset = usize::try_from(offset).unwrap();
        into.copy_from_slice(&data[offset..offset + into.len()]);
        calls += into.len();
        Ok(())
    });
    assert!(calls <= MAX_READ as usize);
    if let Ok(info) = &report {
        assert_eq!(calls, info.metadata_bytes_read as usize);
    }
    report
}

#[test]
fn mixed_tracks_and_fixed_width_timing_are_counted() {
    let bytes = [
        ftyp(),
        atom(b"mdat", &[0; 200]),
        movie(
            1,
            1000,
            9_000_000_001,
            &[
                track(1, 3, b"soun"),
                track(0, 1, b"vide"),
                track(0, 2, b"subt"),
            ],
        ),
    ]
    .concat();
    let info = parse(&bytes).unwrap();
    assert_eq!(info.major_brand, "isom");
    assert_eq!(info.movie_timescale, 1000);
    assert_eq!(info.movie_duration_ticks, Some(9_000_000_001));
    assert_eq!(info.movie_duration_ms, Some(9_000_000_001));
    assert_eq!(
        (
            info.tracks,
            info.video_tracks,
            info.audio_tracks,
            info.other_tracks
        ),
        (3, 1, 1, 1)
    );
}

#[test]
fn duration_sentinels_and_conversion_overflow_are_explicit() {
    for (version, ticks, expected, ms) in [
        (0, u64::from(u32::MAX), None, None),
        (1, u64::MAX, None, None),
        (1, u64::MAX - 1, Some(u64::MAX - 1), None),
        (0, 0, Some(0), Some(0)),
        (0, 2, Some(2), Some(666)),
    ] {
        let scale = if version == 1 { 1 } else { 3 };
        let data = [
            ftyp(),
            movie(version, scale, ticks, &[track(version, 1, b"soun")]),
            atom(b"mdat", &[]),
        ]
        .concat();
        let info = parse(&data).unwrap();
        assert_eq!(info.movie_duration_ticks, expected);
        assert_eq!(info.movie_duration_ms, ms);
    }
}

#[test]
fn extended_boxes_and_terminal_mdat_are_header_only() {
    let movie = movie(0, 1000, 1250, &[track(0, 1, b"vide")]);
    let mut data = [
        extended(b"ftyp", b"mp42\0\0\0\0"),
        extended(b"moov", &movie[8..]),
        extended(b"uuid", &[0; 20]),
    ]
    .concat();
    let mdat = data.len();
    data.extend([0, 0, 0, 0, b'm', b'd', b'a', b't']);
    let represented_file = 16 * 1024 * 1024 * 1024;
    let info = inspect(represented_file, |offset, buffer| {
        let at = offset as usize;
        assert!(at + buffer.len() <= mdat + 8);
        buffer.copy_from_slice(&data[at..at + buffer.len()]);
        Ok(())
    })
    .unwrap();
    assert_eq!(info.file_bytes, represented_file);
    assert_eq!(info.major_brand, "mp42");
    assert!(info.metadata_bytes_read < 200);
}

#[test]
fn malformed_box_lengths_and_truncation_stay_inside_parent() {
    let data = standard();
    for size in 0..data.len() {
        assert!(parse(&data[..size]).is_err());
    }
    let overflow = [
        ftyp(),
        [
            1u32.to_be_bytes().as_slice(),
            b"free",
            &u64::MAX.to_be_bytes(),
        ]
        .concat(),
    ]
    .concat();
    assert_eq!(parse(&overflow).unwrap_err(), InvalidBox);
    for child in [
        atom(b"uuid", &[0; 15]),
        vec![0, 0, 0, 0, b'f', b'r', b'e', b'e'],
        vec![0, 0, 0, 20, b't', b'r', b'a', b'k'],
        vec![0, 0, 0, 7, b'f', b'r', b'e', b'e'],
        vec![0, 0, 0, 1, b'f', b'r', b'e', b'e'],
    ] {
        let broken = [ftyp(), atom(b"moov", &child), atom(b"mdat", &[0; 40])].concat();
        assert_eq!(parse(&broken).unwrap_err(), InvalidBox);
    }
}

#[test]
fn unsupported_formats_and_detected_layouts_fail_closed() {
    for (kind, error) in [
        (b"moof", Fragmented),
        (b"mvex", Fragmented),
        (b"cmov", UnsupportedLayout),
        (b"rmra", UnsupportedLayout),
        (b"pssh", UnsupportedLayout),
    ] {
        assert_eq!(
            parse(&[standard(), atom(kind, &[])].concat()).unwrap_err(),
            error
        );
        let children = [atom(kind, &[]), track(0, 1, b"soun")].concat();
        assert_eq!(
            parse(&[ftyp(), atom(b"moov", &children)].concat()).unwrap_err(),
            error
        );
    }
    assert_eq!(
        parse(&[atom(b"ftyp", b"qt  \0\0\0\0"), atom(b"mdat", &[])].concat()).unwrap_err(),
        UnsupportedBrand
    );
    assert_eq!(
        parse(&[ftyp(), atom(b"moov", &atom(b"mvhd", &[2, 0, 0, 0]))].concat()).unwrap_err(),
        UnsupportedVersion
    );
}

#[test]
fn duplicate_missing_and_misnested_required_children_fail() {
    assert_eq!(
        parse(&[standard(), ftyp()].concat()).unwrap_err(),
        DuplicateBox
    );
    assert_eq!(
        parse(&[standard(), movie(0, 1000, 0, &[track(0, 1, b"vide")])].concat()).unwrap_err(),
        DuplicateBox
    );
    let duplicate = [
        ftyp(),
        movie(0, 1000, 0, &[track(0, 1, b"vide"), track(0, 1, b"soun")]),
        atom(b"mdat", &[]),
    ]
    .concat();
    assert_eq!(parse(&duplicate).unwrap_err(), InvalidTrack);
    let no_track = [ftyp(), movie(0, 1000, 1, &[]), atom(b"mdat", &[])].concat();
    assert_eq!(parse(&no_track).unwrap_err(), MissingBox);
    let track = track(0, 1, b"vide");
    let duplicate_track_header = atom(
        b"trak",
        &[track[8..].to_vec(), atom(b"tkhd", &timed(0, 84, 2, 0))].concat(),
    );
    assert_eq!(
        parse(&[ftyp(), movie(0, 1, 1, &[duplicate_track_header])].concat()).unwrap_err(),
        DuplicateBox
    );
    let nested = atom(b"trak", &atom(b"mdia", &atom(b"trak", &track)));
    assert_eq!(
        parse(&[ftyp(), movie(0, 1000, 0, &[nested]), atom(b"mdat", &[])].concat()).unwrap_err(),
        InvalidBox
    );
}

#[test]
fn both_timescales_must_be_nonzero() {
    assert_eq!(
        parse(&[ftyp(), movie(0, 0, 1, &[track(0, 1, b"vide")])].concat()).unwrap_err(),
        InvalidTimescale
    );
    let mut data = standard();
    let at = data.windows(4).position(|bytes| bytes == b"mdhd").unwrap() + 16;
    data[at..at + 4].fill(0);
    assert_eq!(parse(&data).unwrap_err(), InvalidTimescale);
}

#[test]
fn track_box_and_read_budgets_are_independently_enforced() {
    let tracks: Vec<_> = (1..=MAX_TRACKS as u32 + 1)
        .map(|id| track(0, id, b"vide"))
        .collect();
    let at_limit = [
        ftyp(),
        movie(0, 1000, 0, &tracks[..MAX_TRACKS]),
        atom(b"mdat", &[]),
    ]
    .concat();
    assert_eq!(parse(&at_limit).unwrap().tracks, MAX_TRACKS as u8);
    assert_eq!(
        parse(&[ftyp(), movie(0, 1000, 0, &tracks)].concat()).unwrap_err(),
        TrackLimit
    );
    let normal = [ftyp(), atom(b"free", &[]).repeat(MAX_BOXES as usize)].concat();
    assert_eq!(parse(&normal).unwrap_err(), BoxLimit);
    let large = [
        extended(b"ftyp", b"mp42\0\0\0\0"),
        extended(b"free", &[]).repeat(MAX_BOXES as usize - 1),
    ]
    .concat();
    assert_eq!(parse(&large).unwrap_err(), ReadLimit);
}

#[test]
fn deterministic_malformed_inputs_do_not_panic_or_escape_ranges() {
    let mut rng = 0x6d2b79f5u32;
    let mut byte = || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng as u8
    };
    for size in (0..256).cycle().take(1024) {
        let input: Vec<_> = (0..size).map(|_| byte()).collect();
        assert!(parse(&input).is_err());
    }
    let mut valid = standard();
    for i in 0..valid.len() {
        valid[i] ^= 255;
        let _ = parse(&valid);
        valid[i] ^= 255;
    }
}
