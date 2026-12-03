use std::path::Path;

use anyhow::{ensure, Context, Result};
use struo_core::events::profile::ProfileActivity;
use struo_frontend::analysis::DeclaredLocalState;

use super::super::{completed_outputs, workspace_path, DeclaredActionContext};

pub(in crate::commands::graph::analysis::actions) async fn complete(
    context: &DeclaredActionContext<'_>,
    action: &struo_core::Action,
    declared: &struo_frontend::analysis::DeclaredAction,
    result: &mut struo_cas::ActionResult,
    lease: &struo_core::ExecutionPermit,
    expected: struo_cas::Digest,
) -> Result<()> {
    super::validate_inputs(context, declared, expected, lease).await?;
    if let Some(state) = &declared.local_state {
        let _capture = (!state.outputs.is_empty())
            .then(|| lease.profile_span(ProfileActivity::OutputCapture))
            .flatten();
        publish(context.workspace, state).await?;
    }
    if struo_core::Executor::resolve(action)? == struo_core::Executor::Local
        && completed_outputs::enabled(context, action, declared)
    {
        completed_outputs::capture(context, declared, result, lease).await?;
        super::validate_inputs(context, declared, expected, lease).await?;
    } else if declared
        .local_state
        .as_ref()
        .is_some_and(|state| !state.outputs.is_empty())
    {
        let outputs = declared
            .outputs
            .iter()
            .map(|path| workspace_path(path, "local state output"))
            .collect::<Result<Vec<_>>>()?;
        result.outputs.extend(
            struo_core::capture_outputs_admitted(
                &outputs,
                context.workspace,
                context.cache,
                struo_core::OutputSymlinkMode::default(),
                Some(lease),
            )
            .await?,
        );
        super::validate_inputs(context, declared, expected, lease).await?;
    }
    Ok(())
}

async fn publish(workspace: &Path, state: &DeclaredLocalState) -> Result<()> {
    if state.outputs.is_empty() {
        return Ok(());
    }
    let root = tokio::fs::canonicalize(workspace.join(&state.path)).await?;
    for (output, source) in &state.outputs {
        let source = root.join(source);
        let destination = workspace.join(output);
        let metadata = tokio::fs::symlink_metadata(&source)
            .await
            .with_context(|| format!("reading local state output source for `{output}`"))?;
        ensure!(
            metadata.is_file() && tokio::fs::canonicalize(&source).await?.starts_with(&root),
            "local state output source must be a regular file inside its state family"
        );
        let parent = destination.parent().context("state output has no parent")?;
        tokio::fs::create_dir_all(parent).await?;
        let file = tempfile::NamedTempFile::new_in(parent)?;
        tokio::fs::copy(&source, file.path()).await?;
        file.persist(&destination)
            .context("publishing local state output")?;
    }
    Ok(())
}
