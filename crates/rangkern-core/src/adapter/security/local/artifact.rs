use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
};

use sha2::{Digest, Sha256};

use crate::adapter::security::DecisionCode;

const MAX_ARTIFACT_BYTES: u64 = 16 * 1024 * 1024;

pub(super) fn safe_relative_path(path: &str) -> bool {
    path.len() <= 256
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        })
}

#[derive(Debug, Eq, PartialEq)]
struct Stamp {
    device: u64,
    inode: u64,
    len: u64,
    mode: u32,
    uid: u32,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl From<&Metadata> for Stamp {
    fn from(meta: &Metadata) -> Self {
        Self {
            device: meta.dev(),
            inode: meta.ino(),
            len: meta.len(),
            mode: meta.mode(),
            uid: meta.uid(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

pub(crate) struct VerifiedArtifact {
    path: PathBuf,
    file: File,
    stamp: Stamp,
}

impl VerifiedArtifact {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn recheck(&self) -> Result<(), DecisionCode> {
        let descriptor = self
            .file
            .metadata()
            .map_err(|_| DecisionCode::ArtifactChanged)?;
        let path = path_metadata(&self.path).map_err(|_| DecisionCode::ArtifactChanged)?;
        if Stamp::from(&descriptor) != self.stamp || Stamp::from(&path) != self.stamp {
            return Err(DecisionCode::ArtifactChanged);
        }
        Ok(())
    }
}

pub(super) fn verify(
    root: &Path,
    relative: &str,
    expected: [u8; 32],
) -> Result<VerifiedArtifact, DecisionCode> {
    use DecisionCode::*;
    if !root.is_absolute() || !safe_relative_path(relative) {
        return Err(UnsafeArtifact);
    }
    let path = root.join(relative);
    let metadata = path_metadata(&path)?;
    check_regular(&metadata)?;
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
        .map_err(|_| UnsafeArtifact)?;
    let opened = file.metadata().map_err(|_| UnsafeArtifact)?;
    check_regular(&opened)?;
    let stamp = Stamp::from(&opened);
    if Stamp::from(&metadata) != stamp {
        return Err(ArtifactChanged);
    }
    let mut header = [0; 32];
    file.read_exact(&mut header)
        .map_err(|_| UnsupportedArtifact)?;
    check_header(&header)?;

    let mut hasher = Sha256::new();
    hasher.update(header);
    let remaining = MAX_ARTIFACT_BYTES - header.len() as u64 + 1;
    let bytes_read =
        io::copy(&mut (&mut file).take(remaining), &mut hasher).map_err(|_| UnsafeArtifact)?;
    let artifact = VerifiedArtifact { path, file, stamp };
    artifact.recheck()?;
    if bytes_read + header.len() as u64 != artifact.stamp.len {
        return Err(ArtifactChanged);
    }
    if <[u8; 32]>::from(hasher.finalize()) != expected {
        return Err(ArtifactHashMismatch);
    }
    Ok(artifact)
}

fn check_regular(metadata: &Metadata) -> Result<(), DecisionCode> {
    const EXECUTE: u32 = 0o111;
    const UNSAFE_MODE: u32 = 0o6000 | 0o022;
    if !metadata.is_file()
        || metadata.len() > MAX_ARTIFACT_BYTES
        || metadata.mode() & EXECUTE == 0
        || metadata.mode() & UNSAFE_MODE != 0
    {
        return Err(DecisionCode::UnsafeArtifact);
    }
    Ok(())
}

fn path_metadata(path: &Path) -> Result<Metadata, DecisionCode> {
    use DecisionCode::UnsafeArtifact;
    let mut full_path = PathBuf::new();
    let mut parts = path.components().peekable();
    if !matches!(parts.peek(), Some(Component::RootDir)) {
        return Err(UnsafeArtifact);
    }
    while let Some(component) = parts.next() {
        if !matches!(component, Component::RootDir | Component::Normal(_)) {
            return Err(UnsafeArtifact);
        }
        full_path.push(component);
        let metadata = fs::symlink_metadata(&full_path).map_err(|_| UnsafeArtifact)?;
        if metadata.file_type().is_symlink() {
            return Err(UnsafeArtifact);
        }
        if parts.peek().is_none() {
            return Ok(metadata);
        }
        if !metadata.is_dir() {
            return Err(UnsafeArtifact);
        }
    }
    Err(UnsafeArtifact)
}

fn check_header(header: &[u8; 32]) -> Result<(), DecisionCode> {
    let cpu = match std::env::consts::ARCH {
        "x86_64" => 0x0100_0007u32,
        "aarch64" => 0x0100_000cu32,
        _ => return Err(DecisionCode::UnsupportedArtifact),
    };
    if header[0..4] == 0xfeed_facfu32.to_le_bytes()
        && header[4..8] == cpu.to_le_bytes()
        && header[12..16] == 2u32.to_le_bytes()
    {
        Ok(())
    } else {
        Err(DecisionCode::UnsupportedArtifact)
    }
}
