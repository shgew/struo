use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;

use anyhow::{Context, Result};
use struo_cas::Digest;
use struo_frontend::analysis::DeclaredAction;

use super::{lowering, readiness, DeclaredActionContext, Producers};

mod outputs;
mod timestamps;

pub(super) use outputs::{complete, uncompressed_capture};

pub(super) fn scope_action(
    producers: &Producers,
    target: &str,
    declared: &mut DeclaredAction,
) -> Result<()> {
    if !producers.workspace_target(target) {
        return Ok(());
    }
    let state = producers
        .local_state()
        .context("workspace execution state is unavailable")?;
    declared.toolchain_identity = Some(
        Digest::of_bytes(&serde_json::to_vec(&(
            "struo.workspace-action.v2",
            state.workspace_key(),
            &declared.toolchain_identity,
        ))?)
        .to_hex(),
    );
    Ok(())
}

fn receipt(context: &DeclaredActionContext<'_>) -> Result<Option<PathBuf>> {
    if !context.producers.workspace_target(context.target_id) {
        return Ok(None);
    }
    let slot = Digest::of_bytes(&serde_json::to_vec(&(
        "struo.workspace-result.v1",
        context.target_id,
        context.capability,
        context.identifier,
        context.index,
    ))?);
    Ok(Some(
        context
            .workspace
            .join(".struo/local-execution-state/results")
            .join(slot.to_hex()),
    ))
}

pub(super) fn current(context: &DeclaredActionContext<'_>, digest: Digest) -> Result<bool> {
    let Some(path) = receipt(context)? else {
        return Ok(true);
    };
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).context("reading workspace working result"),
    };
    let mut value = String::new();
    file.take(65).read_to_string(&mut value)?;
    Ok(value == digest.to_hex())
}

pub(super) fn remember(context: &DeclaredActionContext<'_>, digest: Digest) -> Result<()> {
    let Some(path) = receipt(context)? else {
        return Ok(());
    };
    let parent = path.parent().context("workspace result has no directory")?;
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(digest.to_hex().as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(&path)
        .context("committing workspace working result")?;
    Ok(())
}

pub(super) async fn begin(
    context: &DeclaredActionContext<'_>,
    declared: &DeclaredAction,
) -> Result<Option<struo_core::LocalStateTransaction>> {
    let Some(state) = &declared.local_state else {
        return Ok(None);
    };
    let manager = context
        .producers
        .local_state()
        .context("local state requires [local_execution_state] enabled = true in struo.toml")?;
    let inputs = state
        .compatibility_inputs
        .iter()
        .map(|path| {
            struo_core::digest_source_path(context.workspace, path).map(|digest| (path, digest))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let compatibility =
        Digest::of_bytes(&serde_json::to_vec(&(&state.compatibility, inputs))?).to_hex();
    let transaction = manager
        .begin(&state.path, &compatibility, state.estimated_growth_bytes)
        .await?;
    timestamps::validate(context.workspace, state, &transaction)?;
    Ok(Some(transaction))
}

pub(super) async fn execute(
    context: &DeclaredActionContext<'_>,
    action: &struo_core::Action,
    declared: &DeclaredAction,
    lease: struo_core::ExecutionPermit,
    state: Option<&struo_core::LocalStateTransaction>,
) -> Result<struo_cas::ActionResult> {
    let mut execute: futures::future::BoxFuture<'_, Result<struo_cas::ActionResult>> =
        Box::pin(readiness::execute(context, action, declared, lease));
    let Some(state) = state else {
        return execute.await;
    };
    let mut interval = tokio::time::interval(std::time::Duration::from_millis(200));
    loop {
        tokio::select! {
            result = &mut execute => return result,
            _ = interval.tick() => state.check_capacity()?,
        }
    }
}

pub(super) async fn validate_inputs(
    context: &DeclaredActionContext<'_>,
    declared: &DeclaredAction,
    expected: Digest,
    lease: &struo_core::ExecutionPermit,
) -> Result<()> {
    let started = std::time::Instant::now();
    let mut generated = BTreeMap::new();
    for input in &declared.inputs {
        let mut candidate = input.as_str();
        loop {
            if let Some((path, value)) = context.available_inputs.get_key_value(candidate) {
                generated.insert(path, value);
            }
            let Some((parent, _)) = candidate.rsplit_once('/') else {
                break;
            };
            candidate = parent;
        }
        generated.extend(super::generated_input_children(
            context.available_inputs,
            input,
        ));
    }
    for (path, input) in generated {
        anyhow::ensure!(
            context.source_digest_cache.map_or_else(
                || struo_core::existing_output_matches_digest(
                    &context.workspace.join(path),
                    input.blob_digest
                ),
                |cache| cache.verify_output(context.workspace, path, input.blob_digest),
            ),
            "generated input {path} changed during workspace action {}; run the build again",
            context.identifier
        );
    }
    let generated_ms = started.elapsed().as_millis();
    let fingerprint =
        struo_core::with_execution_permit(lease.clone(), async { input_digest(context, declared) })
            .await?;
    tracing::debug!(
        target = context.target_id,
        identifier = context.identifier,
        generated_ms,
        fingerprint_ms = started.elapsed().as_millis() - generated_ms,
        "revalidated workspace action inputs"
    );
    anyhow::ensure!(
        fingerprint == expected,
        "inputs changed during workspace action {}; run the build again",
        context.identifier
    );
    Ok(())
}

pub(super) fn input_digest(
    context: &DeclaredActionContext<'_>,
    declared: &DeclaredAction,
) -> Result<Digest> {
    let inherited =
        lowering::with_inherited_env(context.workspace, declared, struo_core::SandboxMode::Off)?;
    let fingerprint = lowering::compose_input_fingerprint_with_available(
        context.workspace,
        inherited.as_ref().unwrap_or(declared),
        context.module_source_digest,
        context.input_action_digests,
        context.available_inputs,
        None,
    )?;
    let sources = fingerprint
        .components
        .iter()
        .filter(|component| component.category == "source")
        .map(|component| (component.label.as_str(), component.digest))
        .collect::<BTreeMap<_, _>>();
    // The fresh baseline must still describe the key prepared before admission.
    // Discovered candidates are absent from that key and validated separately.
    for component in &context.input_fingerprint.components {
        if component.category == "source" {
            anyhow::ensure!(
                sources.get(component.label.as_str()) == Some(&component.digest),
                "inputs changed during workspace action {}; run the build again",
                context.identifier
            );
        }
    }
    Ok(fingerprint.input_digest)
}
