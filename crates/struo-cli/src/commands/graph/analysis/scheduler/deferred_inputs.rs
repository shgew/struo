use std::collections::BTreeMap;
use std::path::{Component, Path};

use anyhow::{Context, Result};
use struo_frontend::GraphTarget;

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PATH_BYTES: usize = 16 * 1024 * 1024;
pub(super) const MEMORY_BYTES: u64 = 8 * (MAX_TOTAL_BYTES + MAX_PATH_BYTES as u64);

pub(super) fn gather(
    workspace: &Path,
    target: &GraphTarget,
    outputs: BTreeMap<String, Vec<String>>,
) -> Result<serde_json::Value> {
    let expansion = target.deferred.as_ref().context("missing expansion")?;
    let workspace = std::fs::canonicalize(workspace)?;
    let mut inputs = BTreeMap::new();
    let mut total_bytes = 0_u64;
    let mut total_entries = 0;
    let mut path_bytes = 0;
    for (producer, roots) in &outputs {
        let patterns = expansion
            .request
            .read
            .get(producer)
            .into_iter()
            .flatten()
            .map(|pattern| glob::Pattern::new(pattern))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut trees = Vec::new();
        let mut roots = roots.iter().collect::<Vec<_>>();
        roots.sort();
        roots.dedup();
        for root in roots {
            anyhow::ensure!(
                !root.is_empty()
                    && Path::new(root)
                        .components()
                        .all(|part| matches!(part, Component::Normal(_))),
                "deferred graph output must be workspace-relative without parent components"
            );
            let root_path = workspace.join(root);
            anyhow::ensure!(
                !std::fs::symlink_metadata(&root_path)?
                    .file_type()
                    .is_symlink(),
                "deferred graph output root must not be a symlink"
            );
            let canonical_root = std::fs::canonicalize(&root_path)?;
            anyhow::ensure!(
                canonical_root.starts_with(&workspace),
                "deferred graph output escapes workspace through a symlink"
            );
            let kind = if std::fs::metadata(&root_path)?.is_dir() {
                "tree"
            } else {
                "file"
            };
            admit_path(&root_path, &mut total_entries, &mut path_bytes)?;
            let mut pending = vec![root_path.clone()];
            let mut files = BTreeMap::new();
            let mut entries = Vec::new();
            while let Some(path) = pending.pop() {
                let metadata = std::fs::symlink_metadata(&path)?;
                if metadata.file_type().is_symlink() {
                    anyhow::ensure!(
                        std::fs::canonicalize(&path)?.starts_with(&canonical_root),
                        "deferred graph input symlink escapes producer output"
                    );
                }
                if metadata.is_dir() {
                    for entry in std::fs::read_dir(&path)? {
                        let path = entry?.path();
                        admit_path(&path, &mut total_entries, &mut path_bytes)?;
                        pending.push(path);
                    }
                    continue;
                }
                let selected = path.strip_prefix(&root_path)?;
                let selected = if selected.as_os_str().is_empty() {
                    path.file_name()
                        .map(Path::new)
                        .context("output has no filename")?
                } else {
                    selected
                };
                let relative = selected
                    .to_str()
                    .context("deferred graph path is not UTF-8")?
                    .replace('\\', "/");
                entries.push(relative.clone());
                if !patterns
                    .iter()
                    .any(|pattern| pattern.matches_path(selected))
                {
                    continue;
                }
                let metadata = std::fs::metadata(&path)?;
                anyhow::ensure!(
                    metadata.is_file(),
                    "deferred graph metadata input is not a regular file"
                );
                let length = metadata.len();
                anyhow::ensure!(
                    length <= MAX_FILE_BYTES,
                    "deferred graph input exceeds 16 MiB"
                );
                total_bytes = total_bytes.saturating_add(length);
                anyhow::ensure!(
                    total_bytes <= MAX_TOTAL_BYTES,
                    "deferred graph inputs exceed 64 MiB"
                );
                use std::io::Read;
                let mut text = String::new();
                std::fs::File::open(&path)?
                    .take(length + 1)
                    .read_to_string(&mut text)?;
                anyhow::ensure!(
                    text.len() as u64 == length,
                    "deferred graph input changed while reading"
                );
                files.insert(relative, text);
            }
            entries.sort();
            entries.dedup();
            trees.push(serde_json::json!({"output": root, "kind": kind, "files": files, "entries": entries}));
        }
        inputs.insert(producer, trees);
    }
    Ok(serde_json::json!({"outputs": outputs, "inputs": inputs}))
}

fn admit_path(path: &Path, entries: &mut usize, bytes: &mut usize) -> Result<()> {
    *entries += 1;
    *bytes = bytes.saturating_add(path.as_os_str().as_encoded_bytes().len());
    anyhow::ensure!(
        *entries <= 100_000,
        "deferred graph input exceeds 100000 entries"
    );
    anyhow::ensure!(
        *bytes <= MAX_PATH_BYTES,
        "deferred graph input path metadata exceeds 16 MiB"
    );
    Ok(())
}
