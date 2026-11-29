use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use struo_cas::Digest;

use crate::WorkspacePath;

/// Ordered lock files and exclusive flags for workspace output publication.
/// Shared ancestors exclude whole-tree replacements without serializing siblings.
pub fn action_output_lock_paths<'a>(
    workspace: &Path,
    outputs: impl IntoIterator<Item = &'a WorkspacePath>,
) -> Vec<(PathBuf, bool)> {
    let directory = workspace.join(".struo/locks/actions");
    let mut paths = BTreeMap::<&Path, bool>::new();
    for output in outputs {
        let path = Path::new(output.as_str());
        paths.insert(path, true);
        for ancestor in path
            .ancestors()
            .skip(1)
            .filter(|path| !path.as_os_str().is_empty())
        {
            paths.entry(ancestor).or_insert(false);
        }
    }
    paths
        .into_iter()
        .map(|(path, exclusive)| {
            let key = Digest::of_bytes(path.as_os_str().as_encoded_bytes());
            (directory.join(format!("{key}.lock")), exclusive)
        })
        .collect()
}
