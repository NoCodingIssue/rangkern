//! Header-only MP4 inspection through a launcher-selected descriptor.

pub const CONTAINER_INFO_CAPABILITY: &str = "media.container.info";

use std::path::Path;

use serde::Serialize;

#[cfg(unix)]
use std::{
    fs::File,
    os::unix::fs::{FileExt, MetadataExt},
};

#[cfg(unix)]
mod mp4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    InvalidArguments,
    ScopeUnavailable,
    FileDenied,
    UnsafeEntry,
    FileTooLarge,
    FileChanged,
    FileUnreadable,
    InvalidBox,
    MissingBox,
    DuplicateBox,
    UnsupportedBrand,
    UnsupportedVersion,
    UnsupportedLayout,
    Fragmented,
    InvalidTimescale,
    InvalidTrack,
    ReadLimit,
    BoxLimit,
    TrackLimit,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema_version: u32,
    capability: &'static str,
    status: &'static str,
    media: Option<Info>,
    error: Option<Problem>,
}

#[derive(Debug, Serialize)]
struct Info {
    profile: &'static str,
    file_bytes: u64,
    major_brand: &'static str,
    movie_timescale: u32,
    movie_duration_ticks: Option<u64>,
    movie_duration_ms: Option<u64>,
    tracks: u8,
    video_tracks: u8,
    audio_tracks: u8,
    other_tracks: u8,
    metadata_bytes_read: u32,
}

impl Report {
    pub fn rejected(error: Problem) -> Self {
        use Problem::*;
        let status = match error {
            ScopeUnavailable | UnsupportedBrand | UnsupportedVersion | UnsupportedLayout
            | Fragmented => "unsupported",
            FileDenied | UnsafeEntry | FileTooLarge | FileChanged | FileUnreadable | ReadLimit
            | BoxLimit | TrackLimit => "denied",
            _ => "invalid",
        };
        Self {
            schema_version: 1,
            capability: CONTAINER_INFO_CAPABILITY,
            status,
            media: None,
            error: Some(error),
        }
    }

    pub fn exit_code(&self) -> u8 {
        if self.error.is_none() { 0 } else { 2 }
    }
}

pub struct MediaScope {
    #[cfg(unix)]
    file: File,
    #[cfg(not(unix))]
    _unavailable: (),
}

impl MediaScope {
    pub fn open(path: &Path) -> Result<Self, Problem> {
        #[cfg(unix)]
        {
            use crate::scoped::{AccessError, selected_file};
            let file = selected_file(path).map_err(|error| match error {
                AccessError::PathDenied => Problem::FileDenied,
                AccessError::UnsafeEntry => Problem::UnsafeEntry,
                AccessError::Changed => Problem::FileChanged,
                AccessError::Unreadable => Problem::FileUnreadable,
                AccessError::TooLarge => Problem::FileTooLarge,
            })?;
            snapshot(&file)?;
            Ok(Self { file })
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            Err(Problem::ScopeUnavailable)
        }
    }

    pub fn info(&self) -> Report {
        #[cfg(unix)]
        match self.inspect() {
            Ok(info) => Report {
                schema_version: 1,
                capability: CONTAINER_INFO_CAPABILITY,
                status: "ok",
                media: Some(info),
                error: None,
            },
            Err(error) => Report::rejected(error),
        }
        #[cfg(not(unix))]
        Report::rejected(Problem::ScopeUnavailable)
    }

    #[cfg(unix)]
    fn inspect(&self) -> Result<Info, Problem> {
        let before = snapshot(&self.file)?;
        let parsed = mp4::inspect(before.size, |offset, bytes| {
            self.file.read_exact_at(bytes, offset).map_err(|error| {
                if error.kind() == std::io::ErrorKind::UnexpectedEof {
                    Problem::FileChanged
                } else {
                    Problem::FileUnreadable
                }
            })
        });
        if snapshot(&self.file)? != before {
            return Err(Problem::FileChanged);
        }
        parsed
    }
}

#[cfg(unix)]
#[derive(Eq, PartialEq)]
struct Stamp {
    device: u64,
    inode: u64,
    size: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
}

#[cfg(unix)]
fn snapshot(file: &File) -> Result<Stamp, Problem> {
    const MAX_FILE: u64 = 64 * 1024 * 1024 * 1024;
    let meta = file.metadata().map_err(|_| Problem::FileUnreadable)?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(Problem::UnsafeEntry);
    }
    if meta.len() > MAX_FILE {
        return Err(Problem::FileTooLarge);
    }
    Ok(Stamp {
        device: meta.dev(),
        inode: meta.ino(),
        size: meta.len(),
        mtime: (meta.mtime(), meta.mtime_nsec()),
        ctime: (meta.ctime(), meta.ctime_nsec()),
    })
}
