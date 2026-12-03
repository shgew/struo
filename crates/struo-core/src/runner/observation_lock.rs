use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::events::profile::{ActionProfile, ProfileActivity};
use crate::{Error, Result, WorkspacePath};

pub(super) async fn acquire(
    workspace: &Path,
    destination: &WorkspacePath,
    profile: Option<&ActionProfile>,
) -> Result<Arc<Vec<File>>> {
    let open = || -> std::io::Result<Vec<(File, bool)>> {
        let directory = workspace.join(".struo/locks/actions");
        std::fs::create_dir_all(&directory)?;
        crate::action_output_lock_paths(workspace, [destination])
            .into_iter()
            .map(|(path, exclusive)| {
                let file = OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(path)?;
                Ok((file, exclusive))
            })
            .collect()
    };
    let fail = |error: std::io::Error| Error::FetchResponse {
        reason: format!("locking retained observation output: {error}"),
    };
    let locks = open().map_err(fail)?;
    for (file, exclusive) in &locks {
        let mut waiting = None;
        loop {
            let result = if *exclusive {
                file.try_lock()
            } else {
                file.try_lock_shared()
            };
            match result {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => {
                    if let Some(profile) = profile {
                        waiting
                            .get_or_insert_with(|| profile.span(ProfileActivity::OutputLockWait));
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(TryLockError::Error(error)) => return Err(fail(error)),
            }
        }
    }
    Ok(Arc::new(locks.into_iter().map(|(file, _)| file).collect()))
}
