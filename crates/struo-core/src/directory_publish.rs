use std::path::Path;

use crate::{Error, Result};

pub(crate) fn publish_atomic_directory(
    logical_path: &str,
    source: &Path,
    destination: &Path,
) -> Result<()> {
    #[cfg(any(target_os = "linux", target_vendor = "apple"))]
    {
        publish_with(source, destination, |source, destination, exchange| {
            rustix::fs::renameat_with(
                rustix::fs::CWD,
                source,
                rustix::fs::CWD,
                destination,
                if exchange {
                    rustix::fs::RenameFlags::EXCHANGE
                } else {
                    rustix::fs::RenameFlags::NOREPLACE
                },
            )
            .map_err(std::io::Error::from)
        })
        .map_err(|source| Error::RestoreOutput {
            path: logical_path.to_string(),
            source,
        })
    }
    #[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
    {
        let _ = (source, destination);
        Err(Error::RestoreOutput {
            path: logical_path.to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "atomic directory publication is unsupported on this host",
            ),
        })
    }
}

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
fn publish_with(
    source: &Path,
    destination: &Path,
    rename: impl FnOnce(&Path, &Path, bool) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let source_metadata = std::fs::symlink_metadata(source)?;
    if !source_metadata.is_dir() || source_metadata.file_type().is_symlink() {
        return Err(std::io::Error::other(
            "atomic publication requires a private directory",
        ));
    }
    let exchange = match std::fs::symlink_metadata(destination) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => true,
        Ok(_) => {
            return Err(std::io::Error::other(
                "atomic directory destination is not a directory",
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    rename(source, destination, exchange)
}

#[cfg(all(test, any(target_os = "linux", target_vendor = "apple")))]
mod tests {
    use super::*;

    #[test]
    fn unsupported_exchange_leaves_both_trees_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("private");
        let destination = temp.path().join("public");
        std::fs::create_dir(&source).unwrap();
        std::fs::create_dir(&destination).unwrap();
        std::fs::write(source.join("new"), b"new bytes").unwrap();
        std::fs::write(destination.join("old"), b"old bytes").unwrap();
        let error = publish_with(&source, &destination, |_, _, exchange| {
            assert!(exchange);
            assert!(destination.join("old").exists());
            Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
        })
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
        assert_eq!(
            std::fs::read(destination.join("old")).unwrap(),
            b"old bytes"
        );
        assert_eq!(std::fs::read(source.join("new")).unwrap(), b"new bytes");
    }

    #[test]
    fn existing_directory_is_exchanged_without_removing_its_name() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("private");
        let destination = temp.path().join("public");
        std::fs::create_dir(&source).unwrap();
        std::fs::create_dir(&destination).unwrap();
        std::fs::write(source.join("new"), b"new bytes").unwrap();
        std::fs::write(destination.join("old"), b"old bytes").unwrap();
        publish_atomic_directory("public", &source, &destination).unwrap();
        assert_eq!(
            std::fs::read(destination.join("new")).unwrap(),
            b"new bytes"
        );
        assert_eq!(std::fs::read(source.join("old")).unwrap(), b"old bytes");
    }
}
