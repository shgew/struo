use std::path::Path;

use crate::{Result, WorkspacePath};

use super::failed;
use crate::execute::canonicalize_existing_prefix;

pub(in crate::execute) fn validate_workspace(
    url: &str,
    destination: &WorkspacePath,
    workspace: &Path,
) -> Result<()> {
    if destination.as_str().is_empty() {
        return Err(failed("destination must not replace the workspace root"));
    }
    crate::outputs::validate_directory_ancestors(workspace, Path::new(destination.as_str()))
        .map_err(|error| failed(format!("invalid destination: {error}")))?;
    let root = workspace
        .canonicalize()
        .map_err(|_| failed("workspace must exist"))?;
    let output = destination.resolve(workspace);
    let resolved = canonicalize_existing_prefix(&output);
    if resolved == root || !resolved.starts_with(&root) {
        return Err(failed("destination escapes or replaces the workspace root"));
    }
    let parsed = reqwest::Url::parse(url.strip_prefix("git+").unwrap_or(url))
        .map_err(|_| failed("invalid source URL"))?;
    if parsed.scheme() != "file" {
        return Ok(());
    }
    let source = parsed
        .to_file_path()
        .map_err(|()| failed("file URL must be absolute"))?;
    // A missing origin can replay a retained observation. Dangling links and
    // inaccessible prefixes cannot establish that its path is disjoint.
    for prefix in source.ancestors() {
        match std::fs::symlink_metadata(prefix) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                prefix
                    .canonicalize()
                    .map_err(|_| failed("source symbolic link cannot be resolved"))?;
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(failed("source path cannot be validated")),
        }
    }
    let input = canonicalize_existing_prefix(&source);
    if source.starts_with(&output)
        || output.starts_with(&source)
        || input.starts_with(&resolved)
        || resolved.starts_with(&input)
    {
        return Err(failed("source and destination overlap"));
    }
    Ok(())
}
