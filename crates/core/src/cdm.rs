//! Local installation checks only. A successful check does not authenticate a
//! module, a subscription or a stream.
use nix::fcntl::{OFlag, open, openat};
use nix::sys::stat::Mode;
use nix::unistd::Uid;
use serde::Serialize;
use std::{fs::File, os::unix::fs::MetadataExt, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CdmState {
    Missing,
    InvalidType,
    WrongOwner,
    UnsafePermissions,
    Empty,
    Unreadable,
    ReadyToTry,
}

impl CdmState {
    pub fn description(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::InvalidType => "expected a regular file in real directories, without symlinks",
            Self::WrongOwner => "file or directory belongs to another user",
            Self::UnsafePermissions => "expected 0700 directories and a 0600 file",
            Self::Empty => "empty file",
            Self::Unreadable => "could not inspect the installation",
            Self::ReadyToTry => "local checks passed · compatibility unverified",
        }
    }
}

fn classify(err: nix::errno::Errno) -> CdmState {
    use nix::errno::Errno;
    match err {
        Errno::ENOENT => CdmState::Missing,
        Errno::ENOTDIR | Errno::ELOOP => CdmState::InvalidType,
        _ => CdmState::Unreadable,
    }
}

fn validate(file: &File, directory: bool) -> Result<(), CdmState> {
    let meta = file.metadata().map_err(|_| CdmState::Unreadable)?;
    if !(if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    }) {
        return Err(CdmState::InvalidType);
    }
    if meta.uid() != Uid::effective().as_raw() {
        return Err(CdmState::WrongOwner);
    }
    let expected = if directory { 0o700 } else { 0o600 };
    if meta.mode() & 0o7777 != expected {
        return Err(CdmState::UnsafePermissions);
    }
    if !directory && meta.len() == 0 {
        return Err(CdmState::Empty);
    }
    Ok(())
}

/// Resolve each component relative to the verified parent. O_PATH avoids
/// opening devices or blocking on FIFOs. Keep the final inode pinned for dlopen.
pub fn checked_file(cache: &Path) -> Result<File, CdmState> {
    let flags = OFlag::O_PATH | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    let cache = File::from(open(cache, flags, Mode::empty()).map_err(classify)?);
    validate(&cache, true)?;
    let drm = File::from(openat(&cache, "drm", flags, Mode::empty()).map_err(classify)?);
    validate(&drm, true)?;
    let file =
        File::from(openat(&drm, "libwidevinecdm.so", flags, Mode::empty()).map_err(classify)?);
    validate(&file, false)?;
    Ok(file)
}
