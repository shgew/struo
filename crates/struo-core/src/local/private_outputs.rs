use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use struo_cas::{CacheProvider, Digest};

use super::Invocation;
use crate::{Error, Result};

pub(super) fn prepare(
    invocation: Invocation<'_>,
    workspace: &Path,
    scratch: Option<&PathBuf>,
    program: &str,
) -> Result<PathBuf> {
    let spawn_error = |source| Error::Spawn {
        program: program.to_owned(),
        source,
    };
    let cwd = match (invocation.cwd, scratch) {
        (Some(cwd), Some(scratch)) if cwd.as_str().starts_with("{{struo.private_root}}") => {
            let path = super::read_only::private_cwd(Path::new(cwd.as_str()), scratch)
                .map_err(spawn_error)?;
            std::fs::create_dir_all(&path).map_err(spawn_error)?;
            path
        }
        _ => invocation
            .cwd
            .map_or_else(|| workspace.to_path_buf(), |cwd| cwd.resolve(workspace)),
    };
    if let Some(scratch) = scratch {
        for output in invocation.outputs {
            if invocation.redirect.stdout == Some(output)
                || invocation.redirect.stderr == Some(output)
            {
                continue;
            }
            if let Some(parent) = output.resolve(scratch).parent() {
                std::fs::create_dir_all(parent).map_err(spawn_error)?;
            }
        }
    }
    Ok(cwd)
}

pub(super) async fn capture(
    invocation: Invocation<'_>,
    scratch: Option<&Arc<tempfile::TempDir>>,
    workspace: &Path,
    cache: &CacheProvider,
    exit_code: i32,
) -> Result<BTreeMap<String, Digest>> {
    let Some(scratch) = scratch.filter(|_| invocation.success_exit_codes.contains(&exit_code))
    else {
        return Ok(BTreeMap::new());
    };
    let redirect = invocation.redirect;
    let files: Vec<_> = invocation
        .outputs
        .iter()
        .filter(|path| redirect.stdout != Some(*path) && redirect.stderr != Some(*path))
        .cloned()
        .collect();
    let mut outputs = crate::remote::import_private_outputs(
        Arc::clone(scratch),
        &files,
        workspace,
        cache,
        invocation.lease,
    )
    .await?;
    let pipes: Vec<_> = [redirect.stdout, redirect.stderr]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    outputs.extend(
        crate::outputs::capture_admitted(
            &pipes,
            workspace,
            cache,
            crate::OutputSymlinkMode::default(),
            invocation.lease,
        )
        .await?,
    );
    Ok(outputs)
}
