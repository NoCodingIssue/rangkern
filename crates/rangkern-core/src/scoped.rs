use std::{
    ffi::{CStr, CString},
    fs::{File, OpenOptions},
    io::{self, Read},
    mem::MaybeUninit,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    },
    path::{Component, Path},
};

#[derive(Clone, Copy, Debug)]
pub(crate) enum AccessError {
    PathDenied,
    UnsafeEntry,
    TooLarge,
    Changed,
    Unreadable,
}

const FLAGS: libc::c_int = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;

pub(crate) struct Dir {
    file: File,
    device: libc::dev_t,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Directory,
    File,
    Other,
}

impl Dir {
    pub fn workspace(path: &Path) -> Result<Self, AccessError> {
        validate_path(path)?;
        let anchor = if path.is_absolute() { "/" } else { "." };
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(FLAGS | libc::O_DIRECTORY)
            .open(anchor)
            .map_err(|_| AccessError::PathDenied)?;
        let mut dir = Self::from_file(file)?;
        for part in path.components() {
            if let Component::Normal(name) = part {
                let name = CString::new(name.as_bytes()).map_err(|_| AccessError::PathDenied)?;
                let file = dir
                    .open(&name, Kind::Directory, false)
                    .map_err(|_| AccessError::PathDenied)?
                    .ok_or(AccessError::PathDenied)?;
                dir = Self::from_file(file)?;
            }
        }
        Ok(dir)
    }

    fn from_file(file: File) -> Result<Self, AccessError> {
        let device = descriptor_stat(&file).map_err(classify)?.st_dev;
        Ok(Self { file, device })
    }

    pub fn kind(&self, name: &str) -> Result<Option<Kind>, AccessError> {
        self.lookup(&entry_name(name.as_bytes())?, true)
            .map(|entry| entry.as_ref().map(kind))
    }

    pub fn directory(&self, name: &str) -> Result<Option<Dir>, AccessError> {
        self.open(&entry_name(name.as_bytes())?, Kind::Directory, true)?
            .map(Self::from_file)
            .transpose()
    }

    pub fn read_descendant(&self, path: &str, max: usize) -> Result<Option<Vec<u8>>, AccessError> {
        let mut parts = path.split('/').peekable();
        let mut parent = None;
        while let Some(part) = parts.next() {
            let dir = parent.as_ref().unwrap_or(self);
            if parts.peek().is_none() {
                return dir.read(part, max);
            }
            let Some(child) = dir.directory(part)? else {
                return Ok(None);
            };
            parent = Some(child);
        }
        Err(AccessError::UnsafeEntry)
    }

    pub fn read(&self, name: &str, max: usize) -> Result<Option<Vec<u8>>, AccessError> {
        self.read_entry(&entry_name(name.as_bytes())?, max)
    }

    fn read_entry(&self, name: &CStr, max: usize) -> Result<Option<Vec<u8>>, AccessError> {
        let Some(mut file) = self.open(name, Kind::File, true)? else {
            return Ok(None);
        };
        let before = descriptor_stat(&file).map_err(classify)?;
        if before.st_nlink != 1 {
            return Err(AccessError::UnsafeEntry);
        }
        if before.st_size < 0 || before.st_size as u64 > max as u64 {
            return Err(AccessError::TooLarge);
        }
        let mut bytes = vec![0; before.st_size as usize];
        file.read_exact(&mut bytes).map_err(|error| {
            if error.kind() == io::ErrorKind::UnexpectedEof {
                AccessError::Changed
            } else {
                classify(error)
            }
        })?;
        match file.read_exact(&mut [0]) {
            Ok(()) if bytes.len() == max => return Err(AccessError::TooLarge),
            Ok(()) => return Err(AccessError::Changed),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {}
            Err(error) => return Err(classify(error)),
        }
        let after = descriptor_stat(&file).map_err(classify)?;
        if after.st_nlink != 1 {
            return Err(AccessError::UnsafeEntry);
        }
        if after.st_size != before.st_size
            || after.st_size as usize != bytes.len()
            || after.st_mtime != before.st_mtime
            || after.st_mtime_nsec != before.st_mtime_nsec
            || after.st_ctime != before.st_ctime
            || after.st_ctime_nsec != before.st_ctime_nsec
        {
            return Err(AccessError::Changed);
        }
        Ok(Some(bytes))
    }

    fn lookup(&self, name: &CStr, confined: bool) -> Result<Option<libc::stat>, AccessError> {
        let mut stat = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: descriptor and C string are live; stat points to writable storage.
        if unsafe {
            libc::fstatat(
                self.file.as_raw_fd(),
                name.as_ptr(),
                stat.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        } < 0
        {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(None)
            } else {
                Err(classify(error))
            };
        }
        // SAFETY: successful fstatat initialized stat.
        let stat = unsafe { stat.assume_init() };
        if stat.st_mode & libc::S_IFMT == libc::S_IFLNK || (confined && stat.st_dev != self.device)
        {
            return Err(AccessError::UnsafeEntry);
        }
        Ok(Some(stat))
    }

    fn open(
        &self,
        name: &CStr,
        expected: Kind,
        confined: bool,
    ) -> Result<Option<File>, AccessError> {
        let Some(before) = self.lookup(name, confined)? else {
            return Ok(None);
        };
        if kind(&before) != expected {
            return Err(AccessError::UnsafeEntry);
        }
        let flags = if expected == Kind::Directory {
            FLAGS | libc::O_DIRECTORY
        } else {
            FLAGS
        };
        // SAFETY: valid open dirfd and live C string; flags don't request creation.
        let fd = unsafe { libc::openat(self.file.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::NotFound {
                Err(AccessError::Changed)
            } else {
                Err(classify(error))
            };
        }
        // SAFETY: successful openat returned a new owned descriptor.
        let file = unsafe { File::from_raw_fd(fd) };
        let after = descriptor_stat(&file).map_err(classify)?;
        if before.st_dev != after.st_dev
            || before.st_ino != after.st_ino
            || kind(&after) != expected
        {
            return Err(AccessError::Changed);
        }
        Ok(Some(file))
    }
}

pub(crate) fn selected_file(path: &Path) -> Result<File, AccessError> {
    validate_path(path)?;
    let raw_leaf = path
        .as_os_str()
        .as_bytes()
        .rsplit(|&byte| byte == b'/')
        .next();
    let parent = path
        .parent()
        .filter(|_| path.is_absolute())
        .ok_or(AccessError::PathDenied)?;
    let leaf = path.file_name().ok_or(AccessError::PathDenied)?.as_bytes();
    if raw_leaf != Some(leaf) {
        return Err(AccessError::PathDenied);
    }
    Dir::workspace(parent)?
        .open(&entry_name(leaf)?, Kind::File, true)?
        .ok_or(AccessError::PathDenied)
}

// An explicitly selected registry input may be relative to the launcher's cwd.
// Catalog metadata never reaches this function as a filesystem pathname.
pub(crate) fn read_selected(path: &Path, max: usize) -> Result<Option<Vec<u8>>, AccessError> {
    validate_path(path)?;
    let leaf = path.file_name().ok_or(AccessError::PathDenied)?.as_bytes();
    if path
        .as_os_str()
        .as_bytes()
        .rsplit(|&byte| byte == b'/')
        .next()
        != Some(leaf)
    {
        return Err(AccessError::PathDenied);
    }
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty());
    Dir::workspace(parent.unwrap_or(Path::new(".")))?.read_entry(&entry_name(leaf)?, max)
}

fn validate_path(path: &Path) -> Result<(), AccessError> {
    if path.as_os_str().is_empty()
        || path.as_os_str().len() > 4096
        || path.components().count() > 128
        || path.components().any(|part| part == Component::ParentDir)
    {
        return Err(AccessError::PathDenied);
    }
    Ok(())
}

fn entry_name(name: &[u8]) -> Result<CString, AccessError> {
    if name.is_empty() || name == b"." || name == b".." || name.contains(&b'/') {
        return Err(AccessError::UnsafeEntry);
    }
    CString::new(name).map_err(|_| AccessError::UnsafeEntry)
}

fn descriptor_stat(file: &File) -> io::Result<libc::stat> {
    let mut stat = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: file owns an open descriptor; stat points to writable storage.
    if unsafe { libc::fstat(file.as_raw_fd(), stat.as_mut_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful fstat initialized stat.
    Ok(unsafe { stat.assume_init() })
}

fn kind(stat: &libc::stat) -> Kind {
    match stat.st_mode & libc::S_IFMT {
        libc::S_IFDIR => Kind::Directory,
        libc::S_IFREG => Kind::File,
        _ => Kind::Other,
    }
}

fn classify(error: io::Error) -> AccessError {
    match error.raw_os_error() {
        Some(libc::ELOOP | libc::ENOTDIR) => AccessError::UnsafeEntry,
        _ => AccessError::Unreadable,
    }
}
