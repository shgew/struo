use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path};
use std::sync::Arc;

use rustix::fs::{self, AtFlags, Mode, OFlags};
use struo_cas::Digest;

use super::{SourceState, SourceTransactionError, SourceTransactionResult};

#[derive(Clone)]
pub(super) struct Directory(pub Arc<File>);

#[derive(Clone)]
pub(super) struct Slot {
    pub directory: Directory,
    pub name: OsString,
}

pub(super) fn invalid(message: impl Into<String>) -> SourceTransactionError {
    SourceTransactionError::Invalid(message.into())
}

impl From<rustix::io::Errno> for SourceTransactionError {
    fn from(error: rustix::io::Errno) -> Self {
        Self::Io(error.into())
    }
}

impl Directory {
    pub fn open(root: &Path) -> SourceTransactionResult<Self> {
        let root = root.canonicalize()?;
        Ok(Self(Arc::new(
            fs::open(root, flags(), Mode::empty())?.into(),
        )))
    }

    pub fn descend(&self, path: &Path, create: bool) -> SourceTransactionResult<Self> {
        let mut current = self.clone();
        for component in path.components() {
            let Component::Normal(name) = component else {
                return Err(invalid(
                    "expected a nonempty relative path without dot components",
                ));
            };
            if create {
                match fs::mkdirat(&current.0, name, Mode::from_raw_mode(0o700)) {
                    Ok(()) => current.sync()?,
                    Err(rustix::io::Errno::EXIST) => {}
                    Err(error) => return Err(io::Error::from(error).into()),
                }
            }
            current = Self(Arc::new(
                fs::openat(&current.0, name, flags(), Mode::empty())?.into(),
            ));
        }
        Ok(current)
    }

    pub fn slot(&self, path: &Path) -> SourceTransactionResult<Slot> {
        if path.as_os_str().is_empty()
            || path
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(invalid(
                "file path must be a nonempty workspace-relative path",
            ));
        }
        Ok(Slot {
            directory: self.descend(path.parent().unwrap_or(Path::new("")), false)?,
            name: path
                .file_name()
                .ok_or_else(|| invalid("missing filename"))?
                .to_owned(),
        })
    }

    pub fn sync(&self) -> SourceTransactionResult<()> {
        self.0.sync_all()?;
        Ok(())
    }

    pub fn device(&self) -> SourceTransactionResult<u64> {
        Ok(self.0.metadata()?.dev())
    }
}

impl Slot {
    pub fn open(&self) -> SourceTransactionResult<Option<File>> {
        let fd = match fs::openat(
            &self.directory.0,
            &self.name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(error) => return Err(io::Error::from(error).into()),
        };
        let file: File = fd.into();
        if !file.metadata()?.is_file() {
            return Err(invalid("transaction paths must name regular files"));
        }
        Ok(Some(file))
    }

    pub fn state(&self) -> SourceTransactionResult<SourceState> {
        match self.open()? {
            Some(mut file) => preimage_file(&mut file),
            None => Ok(SourceState::Absent),
        }
    }

    pub fn matches_output(&self, digest: Digest) -> SourceTransactionResult<bool> {
        match self.open()? {
            Some(mut file) => Ok(digest_file(&mut file)? == digest),
            None => Ok(false),
        }
    }

    pub fn create(&self) -> SourceTransactionResult<File> {
        Ok(fs::openat(
            &self.directory.0,
            &self.name,
            OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )?
        .into())
    }

    pub fn remove(&self) -> SourceTransactionResult<()> {
        fs::unlinkat(&self.directory.0, &self.name, AtFlags::empty())?;
        self.directory.sync()
    }

    pub fn move_to(&self, other: &Self) -> SourceTransactionResult<()> {
        fs::renameat(
            &self.directory.0,
            &self.name,
            &other.directory.0,
            &other.name,
        )?;
        other.directory.sync()?;
        self.directory.sync()
    }

    pub fn link_to(&self, other: &Self) -> SourceTransactionResult<()> {
        fs::linkat(
            &self.directory.0,
            &self.name,
            &other.directory.0,
            &other.name,
            AtFlags::empty(),
        )?;
        other.directory.sync()
    }

    pub fn same_file(&self, other: &Self) -> SourceTransactionResult<bool> {
        match (self.open()?, other.open()?) {
            (Some(left), Some(right)) => Ok(same_identity(&left, &right)?),
            _ => Ok(false),
        }
    }
}

pub(super) fn same_identity(left: &File, right: &File) -> io::Result<bool> {
    let left = left.metadata()?;
    let right = right.metadata()?;
    Ok(left.dev() == right.dev() && left.ino() == right.ino())
}

pub(super) fn digest_file(file: &mut File) -> SourceTransactionResult<Digest> {
    let size = file.metadata()?.len();
    let digest = {
        let mut limited = (&mut *file).take(size);
        let digest = Digest::of_reader(&mut limited)?;
        if limited.limit() != 0 {
            return Err(invalid("file shrank while hashing"));
        }
        digest
    };
    if file.read(&mut [0u8; 1])? != 0 {
        return Err(invalid("file grew while hashing"));
    }
    Ok(digest)
}

fn preimage_file(file: &mut File) -> SourceTransactionResult<SourceState> {
    use sha2::Digest as _;
    let mut remaining = file.metadata()?.len();
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    while remaining != 0 {
        let limit = usize::try_from(remaining)
            .unwrap_or(usize::MAX)
            .min(buffer.len());
        let count = file.read(&mut buffer[..limit])?;
        if count == 0 {
            return Err(invalid("source shrank while hashing"));
        }
        hasher.update(&buffer[..count]);
        remaining -= count as u64;
    }
    if file.read(&mut [0u8; 1])? != 0 {
        return Err(invalid("source grew while hashing"));
    }
    Ok(SourceState::Sha256(Digest::from_bytes(
        hasher.finalize().into(),
    )))
}

fn flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
}
