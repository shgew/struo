use super::filesystem::{invalid, Directory};
use super::{SourceDirectory, SourceTransactionResult, MAX_RECORD_BYTES, MAX_UPDATES};

pub(super) fn normalize(
    guards: &[SourceDirectory],
) -> SourceTransactionResult<Vec<SourceDirectory>> {
    let mut guards = guards.to_vec();
    guards.sort_by(|left, right| left.path.as_str().cmp(right.path.as_str()));
    let mut normalized: Vec<SourceDirectory> = Vec::with_capacity(guards.len());
    for guard in guards {
        if guard.mode.is_some_and(|mode| mode > 0o7777) {
            return Err(invalid("directory mode requires POSIX permission bits"));
        }
        validate_names(&guard.entries)?;
        validate_names(&guard.exclude)?;
        if guard
            .entries
            .iter()
            .any(|name| guard.exclude.binary_search(name).is_ok())
        {
            return Err(invalid(format!(
                "excluded name appears in directory entries at `{}`",
                guard.path
            )));
        }
        if let Some(previous) = normalized.last() {
            if previous.path == guard.path {
                if previous != &guard {
                    return Err(invalid(format!(
                        "conflicting directory guards at `{}`",
                        guard.path
                    )));
                }
                continue;
            }
        }
        normalized.push(guard);
    }
    Ok(normalized)
}

fn validate_names(names: &[String]) -> SourceTransactionResult<()> {
    for name in names {
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
            return Err(invalid(
                "directory guards require literal UTF-8 bare child names",
            ));
        }
    }
    if names.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(invalid("directory guard names must be sorted and unique"));
    }
    Ok(())
}

pub(super) fn validate_states(
    workspace: &Directory,
    guards: &[SourceDirectory],
) -> SourceTransactionResult<()> {
    for guard in guards {
        let directory = workspace.descend(guard.path.as_ref(), false)?;
        if let Some(expected) = guard.mode {
            use std::os::unix::fs::PermissionsExt;
            let actual = directory.0.metadata()?.permissions().mode() & 0o7777;
            if actual != expected {
                return Err(invalid(format!(
                    "directory mode changed at `{}`: expected {expected:o}, found {actual:o}",
                    guard.path
                )));
            }
        }
        let mut entries = Vec::new();
        let mut count = 0usize;
        let mut bytes = 0usize;
        for entry in rustix::fs::Dir::read_from(&*directory.0)? {
            let entry = entry?;
            let raw = entry.file_name().to_bytes();
            if raw == b"." || raw == b".." {
                continue;
            }
            let name = std::str::from_utf8(raw)
                .map_err(|_| invalid(format!("non-UTF8 directory entry at `{}`", guard.path)))?;
            count += 1;
            bytes = bytes.saturating_add(6 * name.len() + 32);
            if count > MAX_UPDATES || bytes > MAX_RECORD_BYTES {
                return Err(invalid(format!(
                    "directory membership exceeds transaction limits at `{}`",
                    guard.path
                )));
            }
            validate_names(&[name.to_owned()])?;
            if guard
                .exclude
                .binary_search_by(|excluded| excluded.as_str().cmp(name))
                .is_err()
            {
                entries.push(name.to_owned());
            }
        }
        entries.sort();
        if entries != guard.entries {
            return Err(invalid(format!(
                "directory membership precondition changed at `{}`",
                guard.path
            )));
        }
    }
    Ok(())
}
