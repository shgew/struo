use std::io::{Read, Write};
use std::path::Path;

use rustix::fs::{self, AtFlags};
use serde::{Deserialize, Serialize};

use super::filesystem::{invalid, Directory, Slot};
use super::{
    SourceChange, SourceProposal, SourceState, SourceTransactionError, SourceTransactionResult,
    MAX_RECORD_BYTES,
};

const STATE: &str = ".struo/source-transactions";

pub(super) struct Active {
    pub directory: Directory,
    state: Directory,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u32,
    proposal: SourceProposal,
}

pub(super) fn state_directory(workspace: &Directory) -> SourceTransactionResult<Directory> {
    let state = workspace.descend(Path::new(STATE), true)?;
    if state.device()? != workspace.device()? {
        return Err(invalid(
            "transaction state must be on the workspace filesystem",
        ));
    }
    Ok(state)
}

pub(super) fn require_clean(workspace: &Directory) -> SourceTransactionResult<()> {
    match workspace.descend(Path::new(&format!("{STATE}/active")), false) {
        Ok(_) => Err(SourceTransactionError::Recovery(
            "pending workspace transaction; invoke recovery first".into(),
        )),
        Err(SourceTransactionError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(())
        }
        Err(error) => Err(error),
    }
}

impl Active {
    pub fn create(state: &Directory) -> SourceTransactionResult<Self> {
        fs::mkdirat(&state.0, "active", fs::Mode::from_raw_mode(0o700))?;
        state.sync()?;
        Self::open(state)
    }

    pub fn open(state: &Directory) -> SourceTransactionResult<Self> {
        Ok(Self {
            directory: state.descend(Path::new("active"), false)?,
            state: state.clone(),
        })
    }

    pub fn new_file(&self, index: usize) -> SourceTransactionResult<Slot> {
        self.directory.slot(Path::new(&format!("new-{index}")))
    }

    pub fn old_file(&self, index: usize) -> SourceTransactionResult<Slot> {
        self.directory.slot(Path::new(&format!("old-{index}")))
    }

    pub fn write_journal(&self, proposal: &SourceProposal) -> SourceTransactionResult<()> {
        let temporary = self.directory.slot(Path::new("journal.tmp"))?;
        let mut file = temporary.create()?;
        serde_json::to_writer(
            &mut file,
            &Journal {
                version: 1,
                proposal: proposal.clone(),
            },
        )
        .map_err(|error| invalid(error.to_string()))?;
        file.write_all(b"\n")?;
        if file.metadata()?.len() > MAX_RECORD_BYTES as u64 {
            return Err(invalid("serialized journal exceeds its size limit"));
        }
        file.sync_all()?;
        temporary.move_to(&self.directory.slot(Path::new("journal.json"))?)
    }

    pub fn commit(&self) -> SourceTransactionResult<()> {
        self.directory
            .slot(Path::new("committed"))?
            .create()?
            .sync_all()?;
        self.directory.sync()
    }

    pub fn cleanup(&self) -> SourceTransactionResult<()> {
        // Remove the recovery record last, so interrupted cleanup remains interpretable.
        for entry in fs::Dir::read_from(&self.directory.0)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .to_str()
                .map_err(|_| invalid("non-UTF8 journal filename"))?;
            if matches!(name, "." | ".." | "journal.json" | "committed") {
                continue;
            }
            if name != "journal.tmp"
                && !["new-", "old-"].iter().any(|prefix| {
                    name.strip_prefix(prefix).is_some_and(|index| {
                        !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit())
                    })
                })
            {
                return Err(invalid("unexpected file in transaction journal"));
            }
            self.directory.slot(Path::new(name))?.remove()?;
        }
        for name in ["journal.json", "committed"] {
            let slot = self.directory.slot(Path::new(name))?;
            if slot.open()?.is_some() {
                slot.remove()?;
            }
        }
        fs::unlinkat(&self.state.0, "active", AtFlags::REMOVEDIR)?;
        self.state.sync()
    }

    fn read_journal(&self) -> SourceTransactionResult<Option<SourceProposal>> {
        let Some(file) = self.directory.slot(Path::new("journal.json"))?.open()? else {
            return Ok(None);
        };
        if file.metadata()?.len() > MAX_RECORD_BYTES as u64 {
            return Err(invalid("journal exceeds its size limit"));
        }
        let mut bytes = Vec::new();
        file.take(MAX_RECORD_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_RECORD_BYTES {
            return Err(invalid("journal exceeds its size limit"));
        }
        let journal: Journal = super::parsing::from_slice(&bytes)?;
        if journal.version != 1 {
            return Err(invalid("unsupported source transaction journal version"));
        }
        super::prepare::validate_destinations(&journal.proposal.updates)?;
        Ok(Some(journal.proposal))
    }
}

pub(super) fn recover_workspace(workspace: &Path) -> SourceTransactionResult<bool> {
    let workspace = Directory::open(workspace)?;
    let mut lock = fd_lock::RwLock::new(workspace.0.try_clone()?);
    let _guard = lock.write()?;
    if require_clean(&workspace).is_ok() {
        return Ok(false);
    }
    let state = state_directory(&workspace)?;
    let active = Active::open(&state)?;
    if active
        .directory
        .slot(Path::new("committed"))?
        .open()?
        .is_some()
    {
        active.cleanup()?;
    } else if let Some(proposal) = active.read_journal()? {
        rollback(&workspace, &active, &proposal)?;
    } else {
        for entry in fs::Dir::read_from(&active.directory.0)? {
            if entry?.file_name().to_bytes().starts_with(b"old-") {
                return Err(SourceTransactionError::Recovery(
                    "source backups exist without a journal; retained for manual recovery".into(),
                ));
            }
        }
        active.cleanup()?;
    }
    Ok(true)
}

pub(super) fn rollback(
    workspace: &Directory,
    active: &Active,
    proposal: &SourceProposal,
) -> SourceTransactionResult<()> {
    let mut destinations = Vec::with_capacity(proposal.updates.len());
    for (index, update) in proposal.updates.iter().enumerate() {
        let destination = workspace.slot(update.destination.as_ref())?;
        let backup = active.old_file(index)?;
        let current = destination.state()?;
        let staged = active.new_file(index)?;
        let owned = match &update.change {
            SourceChange::Output { digest, .. } => {
                destination.matches_output(*digest)? && staged.same_file(&destination)?
            }
            SourceChange::Delete => false,
        };
        let has_backup = backup.open()?.is_some();
        let restored =
            has_backup && current == update.expected && backup.same_file(&destination)?;
        if has_backup {
            if backup.state()? != update.expected
                || !(current == SourceState::Absent || owned || restored)
            {
                return Err(SourceTransactionError::Recovery(format!(
                    "conflict at `{}`; backups retained",
                    update.destination
                )));
            }
        } else if current != update.expected && !(update.expected == SourceState::Absent && owned) {
            return Err(SourceTransactionError::Recovery(format!(
                "conflict at `{}`; backups retained",
                update.destination
            )));
        }
        destinations.push((destination, backup, owned, has_backup, restored));
    }
    // Validate the whole recovery plan before removing even the first published file.
    for (index, (destination, backup, owned, has_backup, restored)) in
        destinations.iter().enumerate().rev()
    {
        let update = &proposal.updates[index];
        if *owned {
            let SourceChange::Output { digest, .. } = &update.change else {
                unreachable!()
            };
            if !destination.matches_output(*digest)?
                || !active.new_file(index)?.same_file(destination)?
            {
                return Err(SourceTransactionError::Recovery(format!(
                    "file changed during recovery: {}",
                    update.destination
                )));
            }
            destination.remove()?;
        }
        if *has_backup {
            let safe = if *restored {
                destination.state()? == update.expected && backup.same_file(destination)?
            } else {
                destination.state()? == SourceState::Absent
            };
            if !safe || backup.state()? != update.expected {
                return Err(SourceTransactionError::Recovery(format!(
                    "file changed during recovery: {}",
                    update.destination
                )));
            }
            if !restored {
                backup.link_to(destination)?;
            }
            backup.remove()?;
        }
    }
    active.cleanup()
}
