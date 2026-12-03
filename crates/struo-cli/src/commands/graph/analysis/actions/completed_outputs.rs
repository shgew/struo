use anyhow::Result;
use struo_cas::ActionResult;
use struo_core::events::profile::ProfileActivity;
use struo_core::{Action, ExecutionPermit, OutputSymlinkMode, SandboxMode};
use struo_frontend::analysis::DeclaredAction;

use super::DeclaredActionContext;

pub(super) fn enabled(
    context: &DeclaredActionContext<'_>,
    action: &Action,
    declared: &DeclaredAction,
) -> bool {
    context.producers.workspace_target(context.target_id)
        && matches!(
            action,
            Action::RunCommand {
                sandbox: SandboxMode::Off,
                ..
            }
        )
        && context.pipeline.is_some_and(|pipeline| {
            declared
                .outputs
                .iter()
                .any(|path| pipeline.can_publish_completed(context.target_id, path))
        })
}

pub(super) async fn capture(
    context: &DeclaredActionContext<'_>,
    declared: &DeclaredAction,
    result: &mut ActionResult,
    lease: &ExecutionPermit,
) -> Result<()> {
    let pipeline = context.pipeline.expect("completed-output pipeline");
    let outputs = declared
        .outputs
        .iter()
        .map(|path| super::workspace_path(path, "completed output"))
        .collect::<Result<Vec<_>>>()?;
    let paths = outputs
        .iter()
        .filter(|path| pipeline.can_publish_completed(context.target_id, path.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let workspace = context.workspace.to_path_buf();
    let digests = {
        let _capture = lease.profile_span(ProfileActivity::OutputCapture);
        lease
            .run_blocking(move || {
                paths
                    .into_iter()
                    .filter_map(|path| {
                        struo_core::digest_output_file(&path.resolve(&workspace))
                            .transpose()
                            .map(|digest| digest.map(|digest| (path, digest)))
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .await??
    };
    for (path, digest) in &digests {
        pipeline
            .ready(context.target_id, path.as_str(), *digest, context.profile)
            .await?;
        tracing::debug!(
            target = context.target_id,
            path = path.as_str(),
            "published completed action output before capture"
        );
    }
    let captured = struo_core::capture_outputs_admitted(
        &outputs,
        context.workspace,
        context.cache,
        OutputSymlinkMode::default(),
        Some(lease),
    )
    .await?;
    for (path, digest) in digests {
        anyhow::ensure!(
            captured.get(path.as_str()) == Some(&digest),
            "completed output `{}` changed during capture",
            path.as_str()
        );
    }
    result.outputs.extend(captured);
    Ok(())
}
