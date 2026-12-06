use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::store::HOST_COMMAND_OUTPUT_LIMIT;

pub(super) fn input_stamp(path: &Path) -> Result<String> {
    let metadata = std::fs::metadata(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(super::globals::sha256_hex(&serde_json::to_vec(&(
            metadata.dev(),
            metadata.ino(),
            metadata.mode(),
            metadata.len(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        ))?))
    }
    #[cfg(not(unix))]
    {
        Ok(super::globals::sha256_hex(&serde_json::to_vec(&(
            metadata.len(),
            metadata.modified()?.duration_since(std::time::UNIX_EPOCH)?,
        ))?))
    }
}

/// How many environments one stored answer remembers being given under.
/// Shells, editors and launchers each present their own, and a developer
/// moves between a handful of them.
const REMEMBERED_ENVIRONMENTS: usize = 16;

#[derive(Deserialize, Serialize)]
struct Stored {
    key: String,
    output: String,
    /// Digests of the inherited environments the command gave `output` under,
    /// oldest first. Digests only, so no variable's value is persisted.
    environments: Vec<String>,
}

fn read(path: &Path, key: &str) -> Option<Stored> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(HOST_COMMAND_OUTPUT_LIMIT * 2)
        .read_to_end(&mut bytes)
        .ok()?;
    serde_json::from_slice::<Stored>(&bytes)
        .ok()
        .filter(|stored| {
            stored.key == key && stored.output.len() as u64 <= HOST_COMMAND_OUTPUT_LIMIT
        })
}

/// Answer a command from the workspace metadata cache.
///
/// `key` names everything the caller declared the answer to depend on. The
/// inherited environment cannot be declared, so the stored answer is reused
/// only under an environment it was already given under. Under a new one the
/// command runs again, and an unchanged answer adds the environment to the
/// ones remembered instead of replacing them.
pub(super) fn command(
    workspace: &Path,
    slot: &str,
    key: &str,
    environment: &str,
    run: impl FnOnce() -> Result<(String, bool)>,
) -> Result<(String, bool)> {
    let directory = workspace.join(".struo/metadata-v1");
    let path = directory.join(slot);
    let stored = read(&path, key);
    if let Some(stored) = &stored {
        if stored.environments.iter().any(|known| known == environment) {
            return Ok((stored.output.clone(), true));
        }
    }
    let (output, success) = run()?;
    if !success {
        return Ok((output, false));
    }
    let mut environments = stored
        .filter(|stored| stored.output == output)
        .map_or_default(|stored| stored.environments);
    tracing::debug!(
        slot,
        confirmed = !environments.is_empty(),
        "ran a cached host command under an environment it was not asked under"
    );
    environments.push(environment.to_owned());
    let excess = environments.len().saturating_sub(REMEMBERED_ENVIRONMENTS);
    environments.drain(..excess);
    std::fs::create_dir_all(&directory).context("creating metadata cache")?;
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    serde_json::to_writer(
        &mut temporary,
        &Stored {
            key: key.into(),
            output: output.clone(),
            environments,
        },
    )?;
    temporary.flush()?;
    temporary
        .persist(path)
        .context("publishing metadata cache")?;
    Ok((output, true))
}
