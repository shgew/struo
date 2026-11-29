use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

use struo_cas::Digest;

use super::filesystem::{digest_file, invalid, same_identity, Directory, Slot};
use super::journal::{self, Active};
use super::{
    SourceChange, SourceProposal, SourceState, SourceTransaction, SourceTransactionError,
    SourceTransactionResult, SourceUpdate,
};

pub(super) struct Prepared {
    pub proposal: SourceProposal,
    workspace: Directory,
    guards: super::guards::PreparedGuards,
    pub destinations: Vec<Slot>,
    pub outputs: Vec<Option<Output>>,
}

pub(super) struct Output {
    file: File,
    size: u64,
}

pub(super) fn run(
    transaction: &SourceTransaction,
    workspace: &Path,
    outputs: &Path,
    apply: bool,
) -> SourceTransactionResult<SourceProposal> {
    let workspace = Directory::open(workspace)?;
    let outputs = Directory::open(outputs)?;
    let mut lock = fd_lock::RwLock::new(workspace.0.try_clone()?);
    if !apply {
        let _guard = lock.read()?;
        journal::require_clean(&workspace)?;
        return Ok(prepare(transaction, &workspace, &outputs)?.proposal);
    }
    let _guard = lock.write()?;
    journal::require_clean(&workspace)?;
    let prepared = prepare(transaction, &workspace, &outputs)?;
    if prepared.proposal.updates.is_empty() {
        return Ok(prepared.proposal);
    }
    let state = journal::state_directory(&workspace)?;
    let active = Active::create(&state)?;
    if let Err(error) = stage(&prepared, &active) {
        active.cleanup()?;
        return Err(error);
    }
    active.write_journal(&prepared.proposal)?;
    let publish = publish(&prepared, &active);
    if let Err(error) = publish {
        if let Err(recovery) = journal::rollback(&workspace, &active, &prepared.proposal) {
            return Err(SourceTransactionError::Recovery(format!(
                "publication failed ({error}); rollback failed ({recovery})"
            )));
        }
        return Err(error);
    }
    active.commit()?;
    active.cleanup()?;
    Ok(prepared.proposal)
}

pub(super) fn validate_destinations(updates: &[SourceUpdate]) -> SourceTransactionResult<()> {
    let mut previous: Option<&str> = None;
    for update in updates {
        let path = update.destination.as_str();
        if path.is_empty()
            || path
                .split('/')
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case(".struo"))
        {
            return Err(invalid(
                "destination is empty or reserved for workspace runtime state",
            ));
        }
        if let Some(previous) = previous {
            if previous >= path || path.starts_with(&format!("{previous}/")) {
                return Err(invalid(
                    "destinations must be unique, nonoverlapping, and sorted",
                ));
            }
        }
        previous = Some(path);
    }
    // A lexical neighbour is not necessarily a path ancestor (for example a, a-b, a/c).
    for (index, update) in updates.iter().enumerate() {
        if updates[..index].iter().any(|other| {
            update
                .destination
                .strip_prefix(&other.destination)
                .is_some()
        }) {
            return Err(invalid("destination paths overlap"));
        }
    }
    Ok(())
}

pub(super) fn prepare(
    transaction: &SourceTransaction,
    workspace: &Directory,
    outputs: &Directory,
) -> SourceTransactionResult<Prepared> {
    let mut updates = transaction.updates.clone();
    updates.sort_by(|a, b| a.destination.as_str().cmp(b.destination.as_str()));
    validate_destinations(&updates)?;
    let reads = super::reads::normalize(&transaction.reads, &updates)?;
    super::reads::validate_states(workspace, &reads)?;
    let directories = super::directories::normalize(&transaction.directories)?;
    super::directories::validate_states(workspace, &directories)?;
    let guards = super::guards::prepare(&transaction.guards)?;
    let mut destinations = Vec::with_capacity(updates.len());
    let mut output_files = Vec::with_capacity(updates.len());
    let mut source_files = Vec::with_capacity(updates.len());
    for update in &updates {
        let destination = workspace.slot(update.destination.as_ref())?;
        if destination.directory.device()? != workspace.device()? {
            return Err(invalid("destination must be on the workspace filesystem"));
        }
        let source = destination.open()?;
        if let Some(source) = &source {
            if source.metadata()?.nlink() != 1 {
                return Err(invalid("hard-linked destinations are not supported"));
            }
        }
        require_state(&destination, update)?;
        let output = match &update.change {
            SourceChange::Delete => None,
            SourceChange::Output { path, digest } => {
                let mut file = outputs.slot(path.as_ref())?.open()?.ok_or_else(|| {
                    invalid(format!(
                        "declared output `{path}` is missing; deletion must be explicit"
                    ))
                })?;
                let size = file.metadata()?.len();
                if digest_file(&mut file)? != *digest {
                    return Err(invalid(format!("declared output `{path}` digest changed")));
                }
                file.seek(SeekFrom::Start(0))?;
                Some(Output { file, size })
            }
        };
        destinations.push(destination);
        source_files.push(source);
        output_files.push(output);
    }
    super::destinations::validate(&updates, &destinations, &source_files)?;
    for output in output_files.iter().flatten() {
        for source in source_files.iter().flatten() {
            if same_identity(&output.file, source)? {
                return Err(invalid("declared output aliases a source destination"));
            }
        }
    }
    Ok(Prepared {
        proposal: SourceProposal {
            updates,
            guards: transaction.guards.clone(),
            reads,
            directories,
        },
        workspace: workspace.clone(),
        guards,
        destinations,
        outputs: output_files,
    })
}

pub(super) fn require_state(
    destination: &Slot,
    update: &SourceUpdate,
) -> SourceTransactionResult<()> {
    let actual = destination.state()?;
    if actual != update.expected {
        return Err(SourceTransactionError::Precondition {
            path: update.destination.clone(),
            expected: update.expected,
            actual,
        });
    }
    Ok(())
}

pub(super) fn stage(prepared: &Prepared, active: &Active) -> SourceTransactionResult<()> {
    for (index, (update, output)) in prepared
        .proposal
        .updates
        .iter()
        .zip(&prepared.outputs)
        .enumerate()
    {
        if let (SourceChange::Output { digest, .. }, Some(output)) = (&update.change, output) {
            let mut staged = active.new_file(index)?.create()?;
            let mut reader = &output.file;
            let mut remaining = output.size;
            let mut hasher = blake3::Hasher::new();
            let mut buffer = vec![0u8; 64 * 1024];
            while remaining != 0 {
                let limit = usize::try_from(remaining)
                    .unwrap_or(usize::MAX)
                    .min(buffer.len());
                let count = reader.read(&mut buffer[..limit])?;
                if count == 0 {
                    return Err(invalid("declared output shrank while staging"));
                }
                staged.write_all(&buffer[..count])?;
                hasher.update(&buffer[..count]);
                remaining -= count as u64;
            }
            if reader.read(&mut [0u8; 1])? != 0
                || Digest::from_bytes(*hasher.finalize().as_bytes()) != *digest
            {
                return Err(invalid("declared output changed while staging"));
            }
            if let Some(old) = prepared.destinations[index].open()? {
                staged.set_permissions(std::fs::Permissions::from_mode(
                    old.metadata()?.mode() & 0o777,
                ))?;
            }
            staged.sync_all()?;
        }
    }
    active.directory.sync()
}

pub(super) fn publish(prepared: &Prepared, active: &Active) -> SourceTransactionResult<()> {
    for (destination, update) in prepared.destinations.iter().zip(&prepared.proposal.updates) {
        require_state(destination, update)?;
    }
    super::reads::validate_states(&prepared.workspace, &prepared.proposal.reads)?;
    super::directories::validate_states(&prepared.workspace, &prepared.proposal.directories)?;
    super::guards::validate(&prepared.guards)?;
    for (index, (destination, update)) in prepared
        .destinations
        .iter()
        .zip(&prepared.proposal.updates)
        .enumerate()
    {
        require_state(destination, update)?;
        if matches!(update.expected, SourceState::Sha256(_)) {
            let backup = active.old_file(index)?;
            destination
                .open()?
                .ok_or_else(|| invalid("source disappeared"))?
                .sync_all()?;
            destination.move_to(&backup)?;
            require_state(&backup, update)?;
        }
        if matches!(update.change, SourceChange::Output { .. }) {
            active.new_file(index)?.link_to(destination)?;
        }
    }
    Ok(())
}
