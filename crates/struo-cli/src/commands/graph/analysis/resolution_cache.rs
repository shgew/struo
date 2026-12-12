//! Remember the graph derived from a workspace's own package manifests.
//!
//! For a project that declares no Struo targets at all, deriving the graph means
//! running the package manager's resolver as a subprocess, decoding its answer,
//! and turning it into one target per compilation unit. On a workspace with a
//! few hundred locked packages that is the largest single cost of an invocation
//! that has nothing to build, and it is paid again on every invocation that
//! touches a source file, because a changed source defeats the build receipt
//! and sends the whole pipeline through derivation again.
//!
//! Reuse is decided by asking the filesystem watcher, not by re-deriving.
//! Derivation reads two things: files in the workspace, and state on the host.
//! The record below names the files, and the watcher reports every workspace
//! path that changed since the record was written, so "no recorded input
//! changed, and no path that appeared matches a pattern that would have
//! selected one" settles the first. The observation ledger settles the second,
//! by asking each host question again and comparing.
//!
//! Without a watcher there is nothing to ask, so the graph is derived. That is
//! deliberate: the alternative would be looking at every manifest in the
//! workspace, which is most of what derivation costs anyway.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use struo_cas::Digest;
use struo_frontend::analysis::{AnalysisEngine, CommandPolicy};
use struo_frontend::{GraphTarget, ResolutionRecord};

use super::cached_graph::{CachedGraph, MAX_BYTES, MEMORY_BYTES};
use super::source_digest_cache::KnownChanges;
use crate::commands::change_tracker::ChangePosition;

const SCHEMA: &str = "struo.resolution.v2";

#[derive(Deserialize, Serialize)]
struct Stored {
    schema: String,
    /// Names the derivation: same name, same question.
    key: String,
    /// Watcher position the recorded inputs describe.
    position: ChangePosition,
    graph: CachedGraph,
    record: ResolutionRecord,
}

#[derive(Serialize)]
struct StoredRef<'a> {
    schema: &'static str,
    key: &'a str,
    position: &'a ChangePosition,
    graph: CachedGraph,
    record: &'a ResolutionRecord,
}

#[derive(Deserialize)]
struct StoredMeta {
    schema: String,
    key: String,
    position: ChangePosition,
    seed_key: String,
    record: ResolutionRecord,
}

#[derive(Serialize)]
struct StoredMetaRef<'a> {
    schema: &'static str,
    key: &'a str,
    position: &'a ChangePosition,
    seed_key: &'a str,
    record: &'a ResolutionRecord,
}

pub struct ResolutionCache {
    path: PathBuf,
    meta_path: PathBuf,
    enabled: bool,
}

impl ResolutionCache {
    pub fn open(workspace: &Path) -> Self {
        let dir = workspace.join(".struo");
        Self {
            path: dir.join("resolution.json"),
            meta_path: dir.join("resolution.meta.json"),
            enabled: enabled(),
        }
    }

    /// The stored derivation metadata and settled-graph seed key, avoiding
    /// decoding the derived graph itself when the settled graph can be reused
    /// directly.
    pub fn reuse_metadata(
        &self,
        analyzer: &AnalysisEngine,
        workspace: &Path,
        key: &str,
        changes: &KnownChanges,
    ) -> Option<(ResolutionRecord, String)> {
        if !self.enabled {
            return None;
        }
        let sources = changes.sources()?;
        let resources = struo_frontend::analysis::analysis_resource_pool();
        let _permit = resources.try_reserve_memory(MEMORY_BYTES)?;
        let file = std::fs::File::open(&self.meta_path).ok()?;
        if file.metadata().ok()?.len() > MAX_BYTES {
            return None;
        }
        let mut text = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut text).ok()?;
        let stored: StoredMeta = serde_json::from_slice(&text).ok()?;
        drop(text);
        if stored.schema != SCHEMA
            || stored.key != key
            || stored.seed_key.is_empty()
            || changes
                .position()
                .is_some_and(|expected| &stored.position != expected)
        {
            return None;
        }
        if stored.record.touched_by(sources) {
            tracing::debug!("workspace manifests moved; deriving the graph again");
            return None;
        }
        let unchanged = unchanged_workspace(changes);
        if let Err(stale) = analyzer.validate_observations(
            workspace,
            &stored.record.observations,
            CommandPolicy::TrustDeclaredInputs,
            &unchanged,
        ) {
            tracing::debug!(
                stale = %stale,
                "graph derivation no longer describes the host"
            );
            return None;
        }
        Some((stored.record, stored.seed_key))
    }

    /// The stored graph, when it was derived from the same question and nothing
    /// it read has moved since.
    #[cfg(test)]
    pub fn reuse(
        &self,
        analyzer: &AnalysisEngine,
        workspace: &Path,
        key: &str,
        changes: &KnownChanges,
    ) -> Option<Vec<GraphTarget>> {
        self.reuse_recorded(analyzer, workspace, key, changes)
            .map(|(graph, _)| graph)
    }

    pub fn reuse_recorded(
        &self,
        analyzer: &AnalysisEngine,
        workspace: &Path,
        key: &str,
        changes: &KnownChanges,
    ) -> Option<(Vec<GraphTarget>, ResolutionRecord)> {
        if !self.enabled {
            return None;
        }
        let Some(sources) = changes.sources() else {
            tracing::debug!("source history is unavailable; deriving the graph again");
            return None;
        };
        let resources = struo_frontend::analysis::analysis_resource_pool();
        let _permit = resources.try_reserve_memory(MEMORY_BYTES)?;
        let file = std::fs::File::open(&self.path).ok()?;
        if file.metadata().ok()?.len() > MAX_BYTES {
            return None;
        }
        let mut text = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut text).ok()?;
        let stored: Stored = serde_json::from_slice(&text).ok()?;
        drop(text);
        if stored.schema != SCHEMA
            || stored.key != key
            || changes
                .position()
                .is_some_and(|expected| &stored.position != expected)
        {
            return None;
        }
        if stored.record.touched_by(sources) {
            tracing::debug!("workspace manifests moved; deriving the graph again");
            return None;
        }
        // Re-running the resolver's own commands is the entire cost this
        // avoids, so they are settled by the program rather than by the answer.
        let unchanged = unchanged_workspace(changes);
        if let Err(stale) = analyzer.validate_observations(
            workspace,
            &stored.record.observations,
            CommandPolicy::TrustDeclaredInputs,
            &unchanged,
        ) {
            tracing::debug!(
                stale = %stale,
                "graph derivation no longer describes the host"
            );
            return None;
        }
        let graph = stored.graph.decode()?;
        tracing::debug!(targets = graph.len(), "reused the derived graph");
        Some((graph, stored.record))
    }

    /// Remember a derivation against the watcher position it describes.
    ///
    /// Without a position there is no window for a later invocation to ask
    /// about, so nothing is written: a record no one can check is dead weight.
    #[cfg(test)]
    pub fn store(
        &self,
        key: &str,
        position: Option<&ChangePosition>,
        graph: &[GraphTarget],
        record: &ResolutionRecord,
    ) {
        self.store_with_seed_key(key, position, graph, record, None);
    }

    pub fn store_with_seed_key(
        &self,
        key: &str,
        position: Option<&ChangePosition>,
        graph: &[GraphTarget],
        record: &ResolutionRecord,
        seed_key: Option<&str>,
    ) {
        let (true, Some(position)) = (self.enabled, position) else {
            return;
        };
        if !record.observations.is_complete() {
            return;
        }
        let resources = struo_frontend::analysis::analysis_resource_pool();
        let Some(_permit) = resources.try_reserve_memory(MEMORY_BYTES) else {
            return;
        };
        let stored = StoredRef {
            schema: SCHEMA,
            key,
            position,
            graph: CachedGraph::encode(graph),
            record,
        };
        let Some(parent) = self.path.parent() else {
            return;
        };
        if let Ok(temporary) = super::cache_record::stage_json(parent, &stored) {
            if temporary
                .as_file()
                .metadata()
                .is_ok_and(|metadata| metadata.len() <= MAX_BYTES)
            {
                let _ = temporary.persist(&self.path);
            }
        }
        if let Some(seed_key) = seed_key {
            let meta = StoredMetaRef {
                schema: SCHEMA,
                key,
                position,
                seed_key,
                record,
            };
            if let Ok(temporary) = super::cache_record::stage_json(parent, &meta) {
                if temporary
                    .as_file()
                    .metadata()
                    .is_ok_and(|metadata| metadata.len() <= MAX_BYTES)
                {
                    let _ = temporary.persist(&self.meta_path);
                }
            }
        }
    }
}

/// Name one derivation.
///
/// The prelude decides what a manifest means, the configuration selects which
/// branches it takes, and the executable implements the globals the resolvers
/// call, so all three are part of the question. So is the set of targets the
/// workspace declared before resolution, which is what the resolvers expand.
pub fn key(
    module_source: &str,
    workspace: &Path,
    configuration: Digest,
    executable_identity: &str,
    seeds: &[&[struo_frontend::Target]],
) -> Option<String> {
    let workspace = std::fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    let mut bytes = Vec::new();
    let mut part = |value: &[u8]| {
        bytes.extend_from_slice(&(value.len() as u64).to_le_bytes());
        bytes.extend_from_slice(value);
    };
    part(SCHEMA.as_bytes());
    part(executable_identity.as_bytes());
    part(module_source.as_bytes());
    part(workspace.to_string_lossy().as_bytes());
    part(configuration.to_hex().as_bytes());
    part(&serde_json::to_vec(seeds).ok()?);
    Some(Digest::of_bytes(&bytes).to_hex())
}

fn unchanged_workspace(changes: &KnownChanges) -> struo_frontend::analysis::UnchangedWorkspace {
    match (changes.sources(), changes.outputs()) {
        (Some(sources), Some(outputs)) => {
            let mut paths = sources.clone();
            paths.extend(outputs.iter().cloned());
            struo_frontend::analysis::UnchangedWorkspace::Except(paths)
        }
        _ => struo_frontend::analysis::UnchangedWorkspace::Unknown,
    }
}

/// Turn off reusing derived graphs, to confirm a graph came from the workspace
/// rather than from a record of it.
fn enabled() -> bool {
    !matches!(
        std::env::var("STRUO_RESOLUTION_CACHE").ok().as_deref(),
        Some("0" | "false")
    )
}

/// Whether any changed path is one the derivation would have read.
///
/// Exposed for tests over [`ResolutionRecord`], which owns the matching rules.
#[cfg(test)]
pub(super) fn touched(
    record: &ResolutionRecord,
    changed: &std::collections::BTreeSet<String>,
) -> bool {
    record.touched_by(changed)
}

#[cfg(test)]
mod tests;
