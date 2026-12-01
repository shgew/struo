use std::fs::{self, FileType};
use std::io::ErrorKind;
use std::path::Path;

use super::{invalid, RemoteIoLimits, Result};

pub(super) fn validate_source(source: &Path) -> Result<()> {
    reject_implicit_fallback(source)?;
    let dot_git = source.join(".git");
    let metadata = match entry_type(&dot_git)? {
        Some(kind) if kind.is_dir() => dot_git,
        Some(_) => {
            return Err(invalid(
                "gitfile-backed or symbolic-link Git metadata is unsupported for local sources",
            ))
        }
        None => source.to_path_buf(),
    };
    reject_pointer(&metadata.join("commondir"))?;
    let objects = metadata.join("objects");
    if !directory_exists(&objects)? {
        return Ok(());
    }
    directory_exists(&objects.join("info"))?;
    reject_pointer(&objects.join("info/alternates"))?;
    reject_pointer(&objects.join("info/http-alternates"))?;

    // Inspect only metadata, without opening objects or following indirect storage paths.
    let mut remaining = RemoteIoLimits::default().max_archive_entries;
    for entry in read_dir(&objects)? {
        let entry = entry.map_err(|_| invalid("cannot inspect local Git object storage"))?;
        let kind = checked_entry(&entry.path(), &mut remaining)?;
        if kind.is_dir() {
            for child in read_dir(&entry.path())? {
                let child =
                    child.map_err(|_| invalid("cannot inspect local Git object storage"))?;
                if !checked_entry(&child.path(), &mut remaining)?.is_file() {
                    return Err(invalid("nested local Git object storage is unsupported"));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn reject_implicit_fallback(source: &Path) -> Result<()> {
    let Some(name) = source.file_name() else {
        return Err(invalid("local Git source must name a repository directory"));
    };
    let mut fallback = name.to_os_string();
    fallback.push(".git");
    if entry_type(&source.with_file_name(fallback))?.is_some() {
        return Err(invalid(
            "implicit local Git .git fallbacks are unsupported; use an explicit repository URL",
        ));
    }
    Ok(())
}

fn entry_type(path: &Path) -> Result<Option<FileType>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata.file_type())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(invalid("cannot inspect local Git metadata")),
    }
}

fn directory_exists(path: &Path) -> Result<bool> {
    match entry_type(path)? {
        Some(kind) if kind.is_dir() => Ok(true),
        Some(_) => Err(invalid("indirect local Git object storage is unsupported")),
        None => Ok(false),
    }
}

fn reject_pointer(path: &Path) -> Result<()> {
    if entry_type(path)?.is_some() {
        return Err(invalid("shared local Git object storage is unsupported"));
    }
    Ok(())
}

fn read_dir(path: &Path) -> Result<fs::ReadDir> {
    fs::read_dir(path).map_err(|_| invalid("cannot inspect local Git object storage"))
}

fn checked_entry(path: &Path, remaining: &mut usize) -> Result<FileType> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or_else(|| invalid("local Git object storage exceeds inspection bounds"))?;
    match entry_type(path)? {
        Some(kind) if kind.is_dir() || kind.is_file() => Ok(kind),
        _ => Err(invalid("indirect local Git object storage is unsupported")),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn local_git_object_file_symlinks_are_rejected_without_following_them() {
        let origin = tempfile::tempdir().unwrap();
        let pack = origin.path().join("objects/pack");
        fs::create_dir_all(&pack).unwrap();
        std::os::unix::fs::symlink("/nonexistent-external-object", pack.join("borrowed.pack"))
            .unwrap();
        let error = validate_source(origin.path()).unwrap_err();
        assert!(error.to_string().contains("indirect local Git"), "{error}");
    }

    #[test]
    fn local_git_object_inspection_has_an_entry_bound() {
        let origin = tempfile::tempdir().unwrap();
        let mut remaining = 0;
        let error = checked_entry(origin.path(), &mut remaining).unwrap_err();
        assert!(error.to_string().contains("inspection bounds"), "{error}");
    }

    #[test]
    fn local_git_implicit_fallback_checks_trim_trailing_slashes_and_reject_dangling_links() {
        let root = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("missing-repository", root.path().join("origin.git")).unwrap();
        for source in [root.path().join("origin"), root.path().join("origin/")] {
            let error = validate_source(&source).unwrap_err();
            assert!(error.to_string().contains("implicit local Git"), "{error}");
        }
    }
}
