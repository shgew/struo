use super::filesystem::{invalid, Directory};
use super::{
    SourceRead, SourceState, SourceTransactionError, SourceTransactionResult, SourceUpdate,
};

pub(super) fn normalize(
    reads: &[SourceRead],
    updates: &[SourceUpdate],
) -> SourceTransactionResult<Vec<SourceRead>> {
    let mut reads = reads.to_vec();
    reads.sort_by(|left, right| left.path.as_str().cmp(right.path.as_str()));
    let mut normalized: Vec<SourceRead> = Vec::with_capacity(reads.len());
    for read in reads {
        if read.mode.is_some_and(|mode| mode > 0o7777)
            || (read.mode.is_some() && read.expected == SourceState::Absent)
        {
            return Err(invalid(
                "semantic read mode requires a present file and POSIX permission bits",
            ));
        }
        if read.path.as_str().is_empty() {
            return Err(invalid(
                "semantic read path must name a workspace-relative file",
            ));
        }
        if let Some(previous) = normalized.last() {
            if previous.path == read.path {
                if previous.expected != read.expected || previous.mode != read.mode {
                    return Err(invalid(format!(
                        "conflicting read expectations at `{}`",
                        read.path
                    )));
                }
                continue;
            }
        }
        if let Ok(index) =
            updates.binary_search_by(|update| update.destination.as_str().cmp(read.path.as_str()))
        {
            if updates[index].expected != read.expected {
                return Err(invalid(format!(
                    "conflicting read/write expectations at `{}`",
                    read.path
                )));
            }
        }
        normalized.push(read);
    }
    Ok(normalized)
}

pub(super) fn validate_states(
    workspace: &Directory,
    reads: &[SourceRead],
) -> SourceTransactionResult<()> {
    for read in reads {
        let actual = match workspace.slot(read.path.as_ref()) {
            Ok(slot) => slot.state()?,
            Err(SourceTransactionError::Io(error))
                if error.kind() == std::io::ErrorKind::NotFound =>
            {
                SourceState::Absent
            }
            Err(error) => return Err(error),
        };
        if actual != read.expected {
            return Err(SourceTransactionError::Precondition {
                path: read.path.clone(),
                expected: read.expected,
                actual,
            });
        }
        if let Some(expected) = read.mode {
            use std::os::unix::fs::PermissionsExt;
            let file = workspace
                .slot(read.path.as_ref())?
                .open()?
                .ok_or_else(|| invalid("semantic read mode file disappeared"))?;
            let actual = file.metadata()?.permissions().mode() & 0o7777;
            if actual != expected {
                return Err(invalid(format!(
                    "source mode changed at `{}`: expected {expected:o}, found {actual:o}",
                    read.path
                )));
            }
        }
    }
    Ok(())
}
