use std::path::Path;

use crate::{Error, Result, WorkspacePath};

// Restoration assumes workspace writers cannot replace ancestors concurrently.
pub(super) fn validate_parent(workspace: &Path, relative: &str) -> Result<()> {
    let normalized = WorkspacePath::try_from(relative)?;
    if normalized.as_str() != relative {
        return Err(failed(
            relative,
            "cached output key must use canonical workspace-relative spelling",
        ));
    }
    let relative = normalized;
    if relative.as_str().is_empty() {
        return Err(failed(
            relative.as_str(),
            "cached output cannot replace the workspace root",
        ));
    }
    let parent = Path::new(relative.as_str())
        .parent()
        .unwrap_or_else(|| Path::new(""));
    validate_directory_ancestors(workspace, parent).map_err(|source| Error::RestoreOutput {
        path: relative.to_string(),
        source,
    })
}

pub(crate) fn validate_directory_ancestors(workspace: &Path, parent: &Path) -> std::io::Result<()> {
    let mut current = workspace.to_path_buf();
    for component in parent.components() {
        if !matches!(component, std::path::Component::Normal(_)) {
            return Err(std::io::Error::other(
                "directory ancestor path is not relative and canonical",
            ));
        }
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(std::io::Error::other("output ancestor is a symbolic link"));
            }
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => {
                return Err(std::io::Error::other("output ancestor is not a directory"));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(source) => return Err(source),
        }
    }
    Ok(())
}

fn failed(path: &str, reason: &str) -> Error {
    Error::RestoreOutput {
        path: path.to_string(),
        source: std::io::Error::other(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escaping_and_root_outputs_but_allows_missing_nested_parents() {
        let workspace = tempfile::tempdir().unwrap();
        for relative in [
            "",
            ".",
            "../outside",
            "/absolute",
            "source/.",
            "source/",
            "source//file",
            "./source",
        ] {
            assert!(
                validate_parent(workspace.path(), relative).is_err(),
                "{relative}"
            );
        }
        validate_parent(workspace.path(), "missing/nested/output").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_internal_and_external_symlink_ancestors_before_staging() {
        let workspace = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        for target in [workspace.path(), external.path()] {
            std::os::unix::fs::symlink(target, workspace.path().join("link")).unwrap();
            assert!(validate_parent(workspace.path(), "link/output").is_err());
            std::fs::remove_file(workspace.path().join("link")).unwrap();
        }
        std::os::unix::fs::symlink(external.path(), workspace.path().join(".struo")).unwrap();
        assert!(super::super::StagingDir::create(workspace.path()).is_err());
        assert!(super::super::output_restore_lock(workspace.path()).is_err());
        assert!(std::fs::read_dir(external.path()).unwrap().next().is_none());
    }
}
