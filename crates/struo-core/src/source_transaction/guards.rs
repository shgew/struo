use std::collections::BTreeMap;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::filesystem::{invalid, same_identity, Directory};
use super::{SourceGuard, SourceState, SourceTransactionResult};

pub(super) struct PreparedGuards {
    declarations: Vec<SourceGuard>,
    roots: BTreeMap<PathBuf, Directory>,
}

fn open(root: &Path) -> SourceTransactionResult<Directory> {
    if root.to_str().is_none() || !root.is_absolute() || root.canonicalize()? != root {
        return Err(invalid(
            "guard root must be a canonical absolute UTF-8 directory",
        ));
    }
    Directory::open(root)
}

pub(super) fn prepare(guards: &[SourceGuard]) -> SourceTransactionResult<PreparedGuards> {
    let mut roots = BTreeMap::new();
    for guard in guards {
        let root = match guard {
            SourceGuard::File { root, read } => {
                super::reads::normalize(std::slice::from_ref(read), &[])?;
                Some(root)
            }
            SourceGuard::Directory { root, directory } => {
                super::directories::normalize(std::slice::from_ref(directory))?;
                Some(root)
            }
            SourceGuard::Environment { name, .. } => {
                if name.is_empty() || name.contains(['=', '\0']) {
                    return Err(invalid(
                        "environment guard requires a nonempty variable name",
                    ));
                }
                None
            }
        };
        if let Some(root) = root {
            if let std::collections::btree_map::Entry::Vacant(entry) = roots.entry(root.clone()) {
                entry.insert(open(root)?);
            }
        }
    }
    let prepared = PreparedGuards {
        declarations: guards.to_vec(),
        roots,
    };
    validate(&prepared)?;
    Ok(prepared)
}

pub(super) fn validate(guards: &PreparedGuards) -> SourceTransactionResult<()> {
    for (root, retained) in &guards.roots {
        if !same_identity(&retained.0, &open(root)?.0)? {
            return Err(invalid("external guard root changed"));
        }
    }
    for guard in &guards.declarations {
        match guard {
            SourceGuard::File { root, read } => {
                super::reads::validate_states(&guards.roots[root], std::slice::from_ref(read))?;
            }
            SourceGuard::Directory { root, directory } => {
                super::directories::validate_states(
                    &guards.roots[root],
                    std::slice::from_ref(directory),
                )?;
            }
            SourceGuard::Environment { name, expected } => {
                let actual = std::env::var_os(name).map_or(SourceState::Absent, |value| {
                    SourceState::of_bytes(value.as_bytes())
                });
                if actual != *expected {
                    return Err(invalid(format!(
                        "environment precondition changed for `{name}`"
                    )));
                }
            }
        }
    }
    Ok(())
}
