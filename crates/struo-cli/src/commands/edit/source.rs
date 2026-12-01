use std::io::Read;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use struo_core::{ResourceRequest, SourceProposal, SourceTransaction};

use crate::cli::Output;

const MAX_PROPOSAL_BYTES: usize = 512 * 1024;
const READ_MEMORY_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Serialize)]
struct SourceResult {
    applied: bool,
    proposal: SourceProposal,
}

#[derive(Serialize)]
struct RecoveryResult {
    recovered: bool,
}

pub async fn sources(
    workspace: &Path,
    output: Output,
    file: Option<PathBuf>,
    outputs: PathBuf,
    check: bool,
) -> Result<()> {
    let workspace = workspace.canonicalize().context("resolving workspace")?;
    let outputs = inside_workspace(&workspace, &outputs)?;
    let file = file
        .map(|file| inside_workspace(&workspace, &file))
        .transpose()?;
    let resources = struo_frontend::analysis::analysis_resource_pool();
    let permit = resources
        .acquire_required(ResourceRequest::new(1, READ_MEMORY_BYTES))
        .await
        .context("reserving source proposal read memory")?;
    let transaction = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let reader: Box<dyn Read> = match file {
            Some(path) => Box::new(
                std::fs::File::open(&path)
                    .with_context(|| format!("reading `{}`", path.display()))?,
            ),
            None => Box::new(std::io::stdin()),
        };
        let mut raw = Vec::with_capacity(MAX_PROPOSAL_BYTES + 1);
        reader
            .take((MAX_PROPOSAL_BYTES + 1) as u64)
            .read_to_end(&mut raw)
            .context("reading source proposal JSON")?;
        anyhow::ensure!(
            raw.len() <= MAX_PROPOSAL_BYTES,
            "source proposal exceeds 512 KiB"
        );
        SourceTransaction::from_json_slice(&raw).context("invalid source proposal JSON")
    })
    .await
    .context("reading source proposal")??;
    let proposal = if check {
        transaction.check(&workspace, &outputs, &resources).await?
    } else {
        transaction.apply(&workspace, &outputs, &resources).await?
    };
    tracing::info!(
        check,
        updates = proposal.updates.len(),
        "source transaction completed"
    );
    let result = SourceResult {
        applied: !check,
        proposal,
    };
    super::write_body(
        output,
        || {
            format!(
                "{}: {} source updates\n",
                if check { "checked" } else { "applied" },
                result.proposal.updates.len()
            )
        },
        &result,
    )
    .await
}

pub async fn recover_sources(workspace: &Path, output: Output) -> Result<()> {
    let resources = struo_frontend::analysis::analysis_resource_pool();
    let result = RecoveryResult {
        recovered: SourceTransaction::recover(workspace, &resources).await?,
    };
    tracing::info!(
        recovered = result.recovered,
        "source transaction recovery completed"
    );
    super::write_body(
        output,
        || {
            if result.recovered {
                "recovered source transaction\n".into()
            } else {
                "no source transaction to recover\n".into()
            }
        },
        &result,
    )
    .await
}

fn inside_workspace(workspace: &Path, path: &Path) -> Result<PathBuf> {
    anyhow::ensure!(
        !path
            .components()
            .any(|part| matches!(part, Component::ParentDir)),
        "source transaction paths must stay inside the workspace"
    );
    let resolved = workspace
        .join(path)
        .canonicalize()
        .with_context(|| format!("resolving `{}`", path.display()))?;
    anyhow::ensure!(
        resolved.starts_with(workspace),
        "source transaction paths must stay inside the workspace"
    );
    Ok(resolved)
}
