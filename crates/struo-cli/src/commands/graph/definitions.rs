use std::path::Path;

use anyhow::Result;
use struo_cas::CacheProvider;
use struo_core::{ResourceLimits, SandboxMode};
use struo_frontend::analysis::AnalysisOptions;
use struo_frontend::GraphTarget;

pub(crate) enum DefinitionScope<'a> {
    All,
    Explicit(&'a str),
    Default,
}

pub(crate) async fn validate_test_child_admission(
    workspace: &Path,
    cache: &CacheProvider,
    mut resolved: super::ResolvedConfiguration,
    sandbox: SandboxMode,
    limits: ResourceLimits,
    portable: bool,
) -> Result<()> {
    if portable {
        let (_, loading) = resolved.load_graph_recorded(workspace)?;
        resolved.loading = loading;
    }
    let (graph, loading) = resolved.load_graph_recorded(workspace)?;
    let mut local = resolved.clone();
    local.loading = loading;
    let _session = super::analysis::BuildSession::new_with_options_with_configuration(
        workspace,
        cache,
        graph,
        AnalysisOptions::default(),
        sandbox,
        &local,
    )
    .await?
    .with_resource_limits(limits);
    Ok(())
}

pub(crate) async fn resolve_definitions(
    workspace: &Path,
    cache: &CacheProvider,
    graph: Vec<GraphTarget>,
    sandbox: SandboxMode,
    limits: ResourceLimits,
    resolved: &super::ResolvedConfiguration,
    scope: DefinitionScope<'_>,
) -> Result<(
    Vec<GraphTarget>,
    crate::commands::test_schedule::DiscoveryHandoff,
)> {
    if !graph.iter().any(|target| target.deferred.is_some()) {
        return Ok((graph, resolved.discovery.clone()));
    }
    let session = super::analysis::BuildSession::new_with_options_with_configuration(
        workspace,
        cache,
        graph,
        AnalysisOptions::default(),
        sandbox,
        resolved,
    )
    .await?
    .with_resource_limits(limits);
    let graph = session.resolve_definitions(scope).await?;
    let handoff = session.discovery_handoff()?;
    Ok((graph, handoff))
}
