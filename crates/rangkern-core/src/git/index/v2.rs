//! Git v2 index framing and counts. Paths borrow the input buffer.
use std::cmp::Ordering;

use serde::Serialize;
use sha1::{Digest, Sha1};

use super::Problem;

pub(super) const MAX_INDEX: usize = 8 * 1024 * 1024;
pub(super) const MAX_ENTRIES: u32 = 100_000;
const MAX_PATH: usize = 4096;
const MAX_EXTENSION: usize = 4 * 1024 * 1024;
const MAX_EXTENSIONS: usize = 64;
const HEADER: usize = 12;
const ENTRY_FIELDS: usize = 62;
const LONG_PATH: usize = 0x0fff;
const CHECKSUM: usize = 20;

#[derive(Debug, Default, Eq, PartialEq, Serialize)]
pub(super) struct Summary {
    pub(super) entries: u32,
    paths: u32,
    stage_zero: u32,
    unmerged_paths: u32,
    regular_files: u32,
    executable_files: u32,
    symlinks: u32,
    gitlinks: u32,
}

#[derive(Debug, Default, Eq, PartialEq, Serialize)]
pub(super) struct Conflicts {
    unmerged_paths: u32,
    stage_1: u32,
    stage_2: u32,
    stage_3: u32,
    truncated: bool,
}

#[derive(Debug, Default)]
pub(super) struct Tallies {
    pub(super) summary: Summary,
    pub(super) conflicts: Conflicts,
}

struct Entry<'a> {
    path: &'a [u8],
    stage: u16,
    mode: u32,
}

pub(super) fn parse(data: &[u8]) -> Result<Tallies, Problem> {
    use Problem::*;

    if data.len() > MAX_INDEX {
        return Err(MetadataTooLarge);
    }
    let trailer_at = data.len().checked_sub(CHECKSUM).ok_or(InvalidIndexHeader)?;
    let (body, trailer) = data.split_at(trailer_at);
    let header = body.first_chunk::<HEADER>().ok_or(InvalidIndexHeader)?;
    if &header[..4] != b"DIRC" {
        return Err(InvalidIndexHeader);
    }
    if be32(&header[4..8]) != 2 {
        return Err(UnsupportedIndexVersion);
    }
    let count = be32(&header[8..12]);
    if count > MAX_ENTRIES {
        return Err(IndexLimitExceeded);
    }
    let entry_start = &body[HEADER..];
    if count as usize > entry_start.len() / 64 {
        return Err(InvalidIndexEntry);
    }
    let checksum: [u8; CHECKSUM] = Sha1::digest(body).into();
    if checksum != trailer {
        return Err(IndexChecksumMismatch);
    }

    let mut tallies = Tallies::default();
    let mut previous = None;
    let mut entry_problem = None;
    let mut rest = entry_start;
    for _ in 0..count {
        let (entry, next) = read_entry(rest)?;
        // Split indexes may store empty replacement names. Detect their required
        // extension before treating those names as malformed ordinary entries.
        if entry_problem.is_none() {
            entry_problem = tallies.add(previous.as_ref(), &entry).err();
        }
        previous = Some(entry);
        rest = next;
    }
    let entry_bytes = entry_start
        .len()
        .checked_sub(rest.len())
        .ok_or(InvalidIndexEntry)?;
    extensions(&entry_start[..entry_bytes], rest, count)?;
    if let Some(problem) = entry_problem {
        return Err(problem);
    }
    Ok(tallies)
}

fn read_entry(bytes: &[u8]) -> Result<(Entry<'_>, &[u8]), Problem> {
    use Problem::*;

    let fixed = bytes
        .first_chunk::<ENTRY_FIELDS>()
        .ok_or(InvalidIndexEntry)?;
    let flags = u16::from_be_bytes([fixed[60], fixed[61]]);
    if flags & 0x4000 != 0 {
        return Err(InvalidIndexEntry);
    }
    let names = &bytes[ENTRY_FIELDS..];
    let mut path_len = usize::from(flags & LONG_PATH as u16);
    if path_len == LONG_PATH {
        let window = &names[..names.len().min(MAX_PATH + 1)];
        path_len = match window.iter().position(|&byte| byte == 0) {
            Some(len) if len >= LONG_PATH => len,
            None if window.len() == MAX_PATH + 1 => return Err(IndexLimitExceeded),
            _ => return Err(InvalidIndexEntry),
        };
    }
    let name_end = ENTRY_FIELDS
        .checked_add(path_len)
        .ok_or(InvalidIndexEntry)?;
    let size = name_end.checked_add(8).ok_or(InvalidIndexEntry)? & !7;
    let (entry, rest) = bytes.split_at_checked(size).ok_or(InvalidIndexEntry)?;
    if entry[name_end..].iter().any(|&byte| byte != 0) {
        return Err(InvalidIndexEntry);
    }
    Ok((
        Entry {
            path: &entry[ENTRY_FIELDS..name_end],
            stage: (flags >> 12) & 3,
            mode: be32(&fixed[24..28]),
        },
        rest,
    ))
}

impl Tallies {
    fn add(&mut self, previous: Option<&Entry<'_>>, entry: &Entry<'_>) -> Result<(), Problem> {
        use Problem::*;

        match entry.mode {
            0o100644 => self.summary.regular_files += 1,
            0o100755 => self.summary.executable_files += 1,
            0o120000 => self.summary.symlinks += 1,
            0o160000 => self.summary.gitlinks += 1,
            0o040000 => return Err(SparseIndex),
            _ => return Err(InvalidIndexEntry),
        }
        if entry.path.contains(&0)
            || entry.path.split(|&byte| byte == b'/').any(|part| {
                part.is_empty()
                    || matches!(part, b"." | b"..")
                    || part.eq_ignore_ascii_case(b".git")
            })
        {
            return Err(InvalidIndexEntry);
        }
        let new_path = match previous {
            None => true,
            Some(prior) => match prior.path.cmp(entry.path) {
                Ordering::Less => true,
                Ordering::Equal if prior.stage > 0 && prior.stage < entry.stage => false,
                _ => return Err(InvalidIndexEntry),
            },
        };
        self.summary.entries += 1;
        if new_path {
            self.summary.paths += 1;
            if entry.stage != 0 {
                self.summary.unmerged_paths += 1;
                self.conflicts.unmerged_paths += 1;
            }
        }
        match entry.stage {
            0 => self.summary.stage_zero += 1,
            1 => self.conflicts.stage_1 += 1,
            2 => self.conflicts.stage_2 += 1,
            _ => self.conflicts.stage_3 += 1,
        }
        Ok(())
    }
}

fn extensions(entries: &[u8], mut bytes: &[u8], count: u32) -> Result<(), Problem> {
    use Problem::*;

    let mut headers = Sha1::new();
    let mut signatures = [[0; 4]; MAX_EXTENSIONS];
    let mut seen = 0;
    while !bytes.is_empty() {
        let (header, rest) = bytes.split_at_checked(8).ok_or(InvalidIndexExtension)?;
        let signature = *header.first_chunk::<4>().ok_or(InvalidIndexExtension)?;
        let size = be32(&header[4..]) as usize;
        if seen == MAX_EXTENSIONS || size > MAX_EXTENSION {
            return Err(IndexLimitExceeded);
        }
        let (payload, next) = rest.split_at_checked(size).ok_or(InvalidIndexExtension)?;
        if signatures[..seen].contains(&signature) {
            return Err(InvalidIndexExtension);
        }
        signatures[seen] = signature;
        seen += 1;
        match &signature {
            b"link" => return Err(SplitIndex),
            b"sdir" => return Err(SparseIndex),
            b"EOIE" => {
                let end = HEADER
                    .checked_add(entries.len())
                    .ok_or(InvalidIndexExtension)?;
                let checksum: [u8; CHECKSUM] = headers.finalize().into();
                if !next.is_empty()
                    || payload.len() != 4 + CHECKSUM
                    || be32(&payload[..4]) as usize != end
                    || checksum != payload[4..]
                {
                    return Err(InvalidIndexExtension);
                }
                return Ok(());
            }
            b"IEOT" => offsets(entries, payload, count)?,
            sig if sig[0].is_ascii_uppercase() => {}
            _ => return Err(UnsupportedIndexExtension),
        }
        headers.update(header);
        bytes = next;
    }
    Ok(())
}

fn offsets(entries: &[u8], payload: &[u8], mut remaining: u32) -> Result<(), Problem> {
    use Problem::InvalidIndexExtension;

    let (version, blocks) = payload.split_at_checked(4).ok_or(InvalidIndexExtension)?;
    let (blocks, tail) = blocks.as_chunks::<8>();
    if be32(version) != 1 || blocks.is_empty() || !tail.is_empty() {
        return Err(InvalidIndexExtension);
    }
    let mut rest = entries;
    for block in blocks {
        let consumed = entries
            .len()
            .checked_sub(rest.len())
            .ok_or(InvalidIndexExtension)?;
        let offset = HEADER.checked_add(consumed).ok_or(InvalidIndexExtension)?;
        let count = be32(&block[4..]);
        if be32(&block[..4]) as usize != offset || count == 0 || count > remaining {
            return Err(InvalidIndexExtension);
        }
        remaining -= count;
        for _ in 0..count {
            (_, rest) = read_entry(rest).map_err(|_| InvalidIndexExtension)?;
        }
    }
    if remaining != 0 || !rest.is_empty() {
        return Err(InvalidIndexExtension);
    }
    Ok(())
}

fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes.try_into().expect("checked four-byte field"))
}

#[cfg(test)]
mod tests;
