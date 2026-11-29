use std::path::{Path, PathBuf};

use crate::{WorkspacePath, WorkspacePathError};

pub(crate) const PRIVATE_ROOT: &str = "{{struo.private_root}}";

/// A symbolic path within the fresh writable root of a confined command.
pub fn private_path(path: &str) -> Result<String, WorkspacePathError> {
    let path = WorkspacePath::try_from(path)?;
    Ok(if path.as_str().is_empty() {
        PRIVATE_ROOT.into()
    } else {
        format!("{PRIVATE_ROOT}/{}", path.as_str())
    })
}

pub(super) fn expand(value: &str, scratch: &Path) -> String {
    value.replace(PRIVATE_ROOT, &scratch.to_string_lossy())
}

pub(crate) fn cwd(path: &Path, scratch: &Path) -> std::io::Result<PathBuf> {
    let Some(path) = path
        .to_str()
        .and_then(|path| path.strip_prefix(PRIVATE_ROOT))
    else {
        return Ok(path.to_path_buf());
    };
    let suffix = if path.is_empty() {
        ""
    } else {
        path.strip_prefix('/')
            .ok_or_else(|| std::io::Error::other("invalid private cwd"))?
    };
    let relative = WorkspacePath::try_from(suffix).map_err(std::io::Error::other)?;
    Ok(relative.resolve(scratch))
}
