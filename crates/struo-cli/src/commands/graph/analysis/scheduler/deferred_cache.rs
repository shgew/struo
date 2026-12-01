use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use struo_cas::Digest;
use struo_frontend::analysis::{
    AnalysisEngine, AnalysisResult, CommandPolicy, ExpandedGraph, UnchangedWorkspace,
};
use struo_frontend::GraphTarget;

use super::super::analysis_memo::AnalysisMemo;

pub(super) fn evaluate(
    engine: &AnalysisEngine,
    memo: &AnalysisMemo,
    workspace: &Path,
    target: &GraphTarget,
    inputs: &serde_json::Value,
) -> Result<ExpandedGraph> {
    let key = memo
        .is_enabled()
        .then_some(())
        .and_then(|()| memo.executable_identity())
        .and_then(|identity| {
            let base = engine.analysis_key(
                target,
                workspace,
                &[],
                &BTreeMap::new(),
                "expand_graph.v2",
                identity,
            )?;
            Some(Digest::of_bytes(&serde_json::to_vec(&(base, inputs)).ok()?).to_hex())
        });
    if let Some(cached) = key.as_deref().and_then(|key| memo.read(key)) {
        if let Ok(targets) = serde_json::from_value::<Vec<GraphTarget>>(cached.provider) {
            if engine.observations_hold(
                workspace,
                &cached.observations,
                CommandPolicy::Rerun,
                &UnchangedWorkspace::Unknown,
            ) {
                let expansion = target.deferred.as_ref().expect("deferred cache request");
                struo_frontend::deferred_graph::validate_promises(expansion, &targets)?;
                return Ok(ExpandedGraph {
                    targets,
                    observations: cached.observations,
                });
            }
        }
    }
    let result = engine.expand_graph(workspace, target, inputs)?;
    if let Some(key) = key.filter(|_| {
        result.observations.is_complete()
            && result
                .targets
                .iter()
                .all(|target| target.deferred.is_none())
    }) {
        memo.write(
            &key,
            &AnalysisResult {
                actions: Vec::new(),
                provider: serde_json::to_value(&result.targets)?,
                declared_outputs: Vec::new(),
                observations: result.observations.clone(),
            },
        );
    }
    Ok(result)
}
