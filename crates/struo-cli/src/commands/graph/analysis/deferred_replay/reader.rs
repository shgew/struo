use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

use struo_cas::CacheProvider;
use struo_frontend::analysis::{AnalysisEngine, CommandPolicy, Observation, UnchangedWorkspace};
use struo_frontend::GraphTarget;

use super::{key, shared, Evidence, Snapshot, MAX_BYTES, MEMORY_BYTES, SCHEMA};

pub(crate) fn replay(
    engine: &AnalysisEngine,
    workspace: &Path,
    seed: Vec<GraphTarget>,
) -> Vec<GraphTarget> {
    settled(engine, workspace, None, &seed).unwrap_or(seed)
}

/// The graph `seed` settled into the last time every promise in it was
/// resolved, when everything that resolution observed still holds. Checking
/// the observations against `engine` also records them there, so what a
/// session then reports having observed includes what the resolution read.
///
/// A workspace without a usable record of its own takes the one another
/// checkout of the same sources shared under `cache_root`, checked the same
/// way at this workspace's path, and keeps it as its own.
pub(in crate::commands::graph::analysis) fn settled(
    engine: &AnalysisEngine,
    workspace: &Path,
    cache_root: Option<&Path>,
    seed: &[GraphTarget],
) -> Option<Vec<GraphTarget>> {
    if !seed.iter().any(|target| target.deferred.is_some()) {
        return None;
    }
    let reason = match read_settled(engine, workspace, seed) {
        Ok(graph) => return Some(graph),
        Err(reason) => reason,
    };
    let shared = cache_root
        .and_then(|root| shared::Slot::open(engine, workspace, root, seed))
        .ok_or("this checkout cannot share one")
        .and_then(|slot| {
            let (snapshot, text) = slot.read()?;
            let (graph, _) = validate(
                engine,
                workspace,
                snapshot,
                Producers::Awaited,
                false,
                &UnchangedWorkspace::Unknown,
            )?;
            if let Some(local) = key(engine, workspace, seed) {
                slot.adopt(workspace, text, &local);
            }
            Ok(graph)
        });
    match shared {
        Ok(graph) => {
            tracing::debug!(
                reason,
                targets = graph.len(),
                "reused the settled graph another checkout shared"
            );
            Some(graph)
        }
        Err(shared) => {
            tracing::debug!(
                reason,
                shared,
                "settled graph is not reusable; resolving the graph again"
            );
            None
        }
    }
}

/// Result of attempting to load a settled graph alongside eager remote action
/// bundle prefetching.
pub(in crate::commands::graph::analysis) struct SettledGraphLoad {
    pub(in crate::commands::graph::analysis) graph: Option<Vec<GraphTarget>>,
    pub(in crate::commands::graph::analysis) slot_remote_key: Option<struo_cas::Digest>,
    pub(in crate::commands::graph::analysis) prefetched_bundle: usize,
}

/// Deterministic remote action-bundle key derived from the settled-graph slot
/// key and the requested root target ID so a fresh checkout can prefetch the
/// bundle and its output blobs in parallel with loading the settled graph.
pub(in crate::commands::graph::analysis) fn action_bundle_key_for_slot(
    slot_remote_key: &struo_cas::Digest,
    root_id: &str,
) -> struo_cas::Digest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"struo.action-bundle.v2\0");
    hasher.update(slot_remote_key.as_bytes());
    hasher.update(b"\0");
    hasher.update(root_id.as_bytes());
    struo_cas::Digest::from_bytes(*hasher.finalize().as_bytes())
}

/// Like [`settled`], also checking the remote cache tier when no local settled
/// graph is stored yet, and overlapping remote action-bundle + output-blob
/// prefetching for `prefetch_roots` with the settled-graph fetch.
#[allow(clippy::too_many_lines)]
pub(in crate::commands::graph::analysis) async fn settled_with_cache(
    engine: &AnalysisEngine,
    workspace: &Path,
    cache: &CacheProvider,
    seed: &[GraphTarget],
    prefetch_roots: &[String],
) -> SettledGraphLoad {
    if !seed.iter().any(|target| target.deferred.is_some()) {
        return SettledGraphLoad {
            graph: None,
            slot_remote_key: None,
            prefetched_bundle: 0,
        };
    }
    let reason = match read_settled(engine, workspace, seed) {
        Ok(graph) => {
            return SettledGraphLoad {
                graph: Some(graph),
                slot_remote_key: None,
                prefetched_bundle: 0,
            };
        }
        Err(reason) => reason,
    };
    let Some(slot) = shared::Slot::open(engine, workspace, cache.root(), seed) else {
        tracing::debug!(
            reason,
            shared = "this checkout cannot share one",
            "settled graph is not reusable; resolving the graph again"
        );
        return SettledGraphLoad {
            graph: None,
            slot_remote_key: None,
            prefetched_bundle: 0,
        };
    };
    let slot_remote_key = Some(slot.remote_key());
    let local_shared = slot.read().and_then(|(snapshot, text)| {
        let (graph, _) = validate(
            engine,
            workspace,
            snapshot,
            Producers::Awaited,
            false,
            &UnchangedWorkspace::Unknown,
        )?;
        if let Some(local) = key(engine, workspace, seed) {
            slot.adopt(workspace, text, &local);
        }
        Ok(graph)
    });
    if let Ok(graph) = local_shared {
        tracing::debug!(
            reason,
            targets = graph.len(),
            "reused the settled graph another checkout shared"
        );
        return SettledGraphLoad {
            graph: Some(graph),
            slot_remote_key,
            prefetched_bundle: 0,
        };
    }
    let shared_err = local_shared.unwrap_err();
    if cache.has_remote() {
        let remote_key = slot.remote_key();
        let staging_dir = workspace.join(".struo/out");
        let strip_header = Some(struo_core::file_blob_prefetch_header());
        let bundle_prefetch = async {
            let mut total = 0usize;
            for root_id in prefetch_roots.iter().take(4) {
                let bundle_key = action_bundle_key_for_slot(&remote_key, root_id);
                total += cache
                    .prefetch_action_bundle_with_outputs(
                        &bundle_key,
                        Some(staging_dir.clone()),
                        strip_header,
                    )
                    .await
                    .unwrap_or(0);
            }
            total
        };
        let (graph, prefetched_bundle) = tokio::join!(
            read_remote_settled(engine, workspace, cache, seed, &slot),
            bundle_prefetch,
        );
        if let Some(graph) = graph {
            tracing::debug!(
                reason,
                targets = graph.len(),
                "reused the settled graph from remote cache"
            );
            return SettledGraphLoad {
                graph: Some(graph),
                slot_remote_key,
                prefetched_bundle,
            };
        }
        tracing::debug!(
            reason,
            shared = shared_err,
            "settled graph is not reusable; resolving the graph again"
        );
        return SettledGraphLoad {
            graph: None,
            slot_remote_key,
            prefetched_bundle,
        };
    }
    tracing::debug!(
        reason,
        shared = shared_err,
        "settled graph is not reusable; resolving the graph again"
    );
    SettledGraphLoad {
        graph: None,
        slot_remote_key,
        prefetched_bundle: 0,
    }
}

async fn read_remote_settled(
    engine: &AnalysisEngine,
    workspace: &Path,
    cache: &CacheProvider,
    seed: &[GraphTarget],
    slot: &shared::Slot,
) -> Option<Vec<GraphTarget>> {
    let hit = cache
        .lookup_action_result_lazy(&slot.remote_key())
        .await
        .ok()??;
    let blob = hit.result.stdout?;
    let folded = cache.get_blob(&blob).await.ok()?;
    let resources = struo_frontend::analysis::analysis_resource_pool();
    let _permit = resources.try_reserve_memory(MEMORY_BYTES)?;
    let (snapshot, text) = slot.decode_remote_folded(&folded).ok()?;
    let (graph, _) = validate(
        engine,
        workspace,
        snapshot,
        Producers::Awaited,
        false,
        &UnchangedWorkspace::Unknown,
    )
    .ok()?;
    let local_key = key(engine, workspace, seed);
    let slot_bg = slot.clone();
    let workspace_bg = workspace.to_path_buf();
    tokio::task::spawn_blocking(move || {
        slot_bg.adopt_remote(&workspace_bg, folded, text, local_key.as_deref());
    });
    Some(graph)
}

/// Whether the targets whose outputs a resolution read have run in the
/// workspace that reads its record.
#[derive(Clone, Copy, PartialEq)]
enum Producers {
    /// The record is this workspace's own, written after they ran.
    Ran,
    /// The record came from another checkout. Each producer is a cacheable
    /// target of the graph, so what it writes here is what the resolution
    /// read there, and an output it has not written yet is not evidence that
    /// anything changed.
    Awaited,
}

/// Read the workspace's own settled graph directly from a precomputed seed key,
/// avoiding decoding the derived graph when it will not be needed.
pub(in crate::commands::graph::analysis) fn settled_by_key(
    engine: &AnalysisEngine,
    workspace: &Path,
    key: &str,
    unchanged: &UnchangedWorkspace,
) -> Option<Vec<GraphTarget>> {
    read(engine, workspace, super::SETTLED, key, false, unchanged)
        .map(|(graph, _)| graph)
        .ok()
}

/// The stored settled graph, or the first reason it no longer answers `seed`.
fn read_settled(
    engine: &AnalysisEngine,
    workspace: &Path,
    seed: &[GraphTarget],
) -> Result<Vec<GraphTarget>, &'static str> {
    let key = key(engine, workspace, seed).ok_or("stored graph settled another derivation")?;
    read(
        engine,
        workspace,
        super::SETTLED,
        &key,
        false,
        &UnchangedWorkspace::Unknown,
    )
    .map(|(graph, _)| graph)
}

/// The graph and evidence an earlier build of the derivation `key` stored with
/// some of its targets still deferred, when everything it observed still
/// holds. Only a later build that adds what it settled itself reads it; no
/// command starts from a graph that is still deferred.
pub(super) fn prior(
    engine: &AnalysisEngine,
    workspace: &Path,
    key: &str,
) -> Option<(Vec<GraphTarget>, Evidence)> {
    read(
        engine,
        workspace,
        super::PARTIAL,
        key,
        true,
        &UnchangedWorkspace::Unknown,
    )
    .ok()
}

/// Whether the workspace stores partial progress of a derivation other than
/// `key`, which this derivation's progress must not replace.
pub(super) fn stores_other(workspace: &Path, key: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Key {
        key: String,
    }
    let resources = struo_frontend::analysis::analysis_resource_pool();
    let Some(_permit) = resources.try_reserve_memory(MEMORY_BYTES) else {
        return true;
    };
    let Ok(file) = std::fs::File::open(workspace.join(".struo").join(super::PARTIAL)) else {
        return false;
    };
    let mut text = Vec::new();
    if file.take(MAX_BYTES + 1).read_to_end(&mut text).is_err() {
        return true;
    }
    serde_json::from_slice::<Key>(&text).map_or(true, |stored| stored.key != key)
}

fn read(
    engine: &AnalysisEngine,
    workspace: &Path,
    name: &str,
    key: &str,
    partial: bool,
    unchanged: &UnchangedWorkspace,
) -> Result<(Vec<GraphTarget>, Evidence), &'static str> {
    let started = std::time::Instant::now();
    let resources = struo_frontend::analysis::analysis_resource_pool();
    let _permit = resources
        .try_reserve_memory(MEMORY_BYTES)
        .ok_or("memory reservation unavailable")?;
    let file = std::fs::File::open(workspace.join(".struo").join(name))
        .map_err(|_| "no settled graph is stored")?;
    if file
        .metadata()
        .map_err(|_| "stored graph is unreadable")?
        .len()
        > MAX_BYTES
    {
        return Err("stored graph exceeds its size limit");
    }
    // The reservation covers the text: parsing it from memory takes a
    // fraction of the time parsing it through a reader does.
    let mut text = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut text)
        .map_err(|_| "stored graph is unreadable")?;
    let read_ms = started.elapsed().as_millis();
    let snapshot: Snapshot =
        serde_json::from_slice(&text).map_err(|_| "stored graph is unreadable")?;
    let parse_ms = started.elapsed().as_millis() - read_ms;
    drop(text);
    if snapshot.schema != SCHEMA {
        return Err("stored graph has another schema");
    }
    if snapshot.key != key {
        return Err("stored graph settled another derivation");
    }
    let result = validate(
        engine,
        workspace,
        snapshot,
        Producers::Ran,
        partial,
        unchanged,
    );
    tracing::debug!(
        name,
        read_ms,
        parse_ms,
        validate_ms = started.elapsed().as_millis() - read_ms - parse_ms,
        ok = result.is_ok(),
        "read stored deferred graph"
    );
    result
}

/// The graph `snapshot` holds, or the first reason it does not describe
/// `workspace` as it is now.
#[allow(clippy::too_many_lines)]
fn validate(
    engine: &AnalysisEngine,
    workspace: &Path,
    snapshot: Snapshot,
    producers: Producers,
    partial: bool,
    unchanged: &UnchangedWorkspace,
) -> Result<(Vec<GraphTarget>, Evidence), &'static str> {
    if snapshot.schema != SCHEMA {
        return Err("stored graph has another schema");
    }
    let graph = snapshot
        .graph
        .decode()
        .ok_or("stored graph is unreadable")?;
    if !partial && graph.iter().any(|target| target.deferred.is_some()) {
        return Err("stored graph still has deferred targets");
    }
    let awaited = Awaited::of(workspace, &snapshot.evidence.outputs, producers);
    snapshot
        .loading
        .as_ref()
        .ok_or("stored graph has no loading evidence")?
        .validate_current()
        .map_err(|_| "loading inputs changed")?;
    for operation in &snapshot.evidence.extractions {
        let struo_frontend::analysis::DeclaredActionOperation::ExtractArchive {
            source,
            destination,
            format,
            strip_components,
        } = operation
        else {
            return Err("stored extraction is not an archive extraction");
        };
        let invalid = "stored extraction no longer fits the workspace";
        struo_core::Action::ExtractArchive {
            source: struo_core::WorkspacePath::try_from(source.as_str()).map_err(|_| invalid)?,
            destination: struo_core::WorkspacePath::try_from(destination.as_str())
                .map_err(|_| invalid)?,
            format: *format,
            strip_components: *strip_components,
            input_digest: None,
        }
        .validate_workspace_paths(workspace)
        .map_err(|_| invalid)?;
    }
    for (path, expected) in &snapshot.evidence.sources {
        if struo_core::digest_source_path(workspace, path).ok() != Some(*expected) {
            return Err("producer sources changed");
        }
    }
    let resolution_obs = snapshot
        .evidence
        .resolution
        .as_ref()
        .ok_or("stored graph has no resolution evidence")?;
    let all_observations: Vec<&_> = std::iter::once(resolution_obs)
        .chain(&snapshot.evidence.observations)
        .collect();
    for observations in &all_observations {
        if observations
            .entries()
            .iter()
            .any(|entry| matches!(entry, Observation::Command { .. }))
        {
            return Err("resolution observed a command");
        }
    }
    let changed_paths = match unchanged {
        UnchangedWorkspace::Except(changed) => Some(changed),
        UnchangedWorkspace::Unknown => None,
    };
    let (obs_err, graph_invalid) = std::thread::scope(|scope| {
        let validate_handle = scope.spawn(|| {
            !engine
                .validate_graph_awaiting_changes(
                    workspace,
                    &graph,
                    &|source| awaited.produces(source),
                    changed_paths,
                )
                .is_empty()
        });
        let worker_count = struo_frontend::analysis::analysis_resource_pool()
            .limits()
            .cpu_slots
            .clamp(1, 8)
            .min(all_observations.len().max(1));
        let next = std::sync::atomic::AtomicUsize::new(0);
        let stale_found = std::sync::Mutex::new(None::<String>);
        let obs_ref = &all_observations;
        let next_ref = &next;
        let stale_ref = &stale_found;
        let awaited_ref = &awaited;
        if worker_count > 1 && all_observations.len() > 4 {
            std::thread::scope(|obs_scope| {
                for _ in 0..worker_count {
                    obs_scope.spawn(move || loop {
                        if stale_ref.lock().expect("stale lock poisoned").is_some() {
                            return;
                        }
                        let idx = next_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(observations) = obs_ref.get(idx) else {
                            return;
                        };
                        let asked;
                        let observations = if awaited_ref.is_empty() {
                            *observations
                        } else {
                            asked = observations.retaining(|entry| {
                                !entry.path().is_some_and(|path| awaited_ref.holds(path))
                            });
                            &asked
                        };
                        if let Some(stale) = engine.first_stale_observation_serial(
                            workspace,
                            observations,
                            CommandPolicy::TrustDeclaredInputs,
                            unchanged,
                        ) {
                            let mut slot = stale_ref.lock().expect("stale lock poisoned");
                            if slot.is_none() {
                                *slot = Some(stale);
                            }
                            return;
                        }
                    });
                }
            });
        } else {
            for observations in &all_observations {
                let asked;
                let observations = if awaited.is_empty() {
                    *observations
                } else {
                    asked = observations
                        .retaining(|entry| !entry.path().is_some_and(|path| awaited.holds(path)));
                    &asked
                };
                if let Some(stale) = engine.first_stale_observation(
                    workspace,
                    observations,
                    CommandPolicy::TrustDeclaredInputs,
                    unchanged,
                ) {
                    *stale_found.lock().expect("stale lock poisoned") = Some(stale);
                    break;
                }
            }
        }
        let stale = stale_found.into_inner().expect("stale lock poisoned");
        let graph_invalid = validate_handle
            .join()
            .expect("graph validation thread panicked");
        (stale, graph_invalid)
    });
    if let Some(stale) = obs_err {
        tracing::debug!(%stale, "stored graph observation no longer holds");
        return Err("host observations changed");
    }
    if graph_invalid {
        return Err("stored graph no longer validates");
    }
    Ok((graph, snapshot.evidence))
}

/// The producer outputs a record names that this workspace does not have yet.
struct Awaited {
    /// Workspace-relative paths.
    outputs: Vec<String>,
    /// The workspace path as observations spell it.
    roots: Vec<String>,
}

impl Awaited {
    fn of(workspace: &Path, written: &BTreeSet<String>, producers: Producers) -> Self {
        let mut roots = vec![struo_core::command_path(workspace)];
        if let Ok(resolved) = std::fs::canonicalize(workspace) {
            roots.push(struo_core::command_path(&resolved));
        }
        roots.dedup();
        let outputs = match producers {
            Producers::Ran => Vec::new(),
            Producers::Awaited => written
                .iter()
                .filter(|output| {
                    std::fs::symlink_metadata(workspace.join(output.as_str()))
                        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
                })
                .cloned()
                .collect(),
        };
        Self { outputs, roots }
    }

    fn is_empty(&self) -> bool {
        self.outputs.is_empty()
    }

    /// Whether a producer writes the workspace-relative `path`, or the files a
    /// source pattern that starts with it matches.
    fn produces(&self, path: &str) -> bool {
        self.outputs.iter().any(|output| {
            path.strip_prefix(output.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }

    /// Whether the host path `path` is one a producer writes.
    fn holds(&self, path: &str) -> bool {
        self.roots.iter().any(|root| {
            path.strip_prefix(root.as_str())
                .and_then(|rest| rest.strip_prefix(['/', '\\']))
                .is_some_and(|relative| self.produces(&relative.replace('\\', "/")))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_below_an_awaited_output_are_awaited() {
        let awaited = Awaited {
            outputs: vec![".struo/out/dep/source".to_string()],
            roots: vec!["/w/app".to_string(), "/private/w/app".to_string()],
        };
        assert!(awaited.produces(".struo/out/dep/source"));
        assert!(awaited.produces(".struo/out/dep/source/**/*"));
        assert!(!awaited.produces(".struo/out/dep/source-old/lib.rs"));
        assert!(!awaited.produces(".struo/out/dep"));
        assert!(!awaited.produces("src/lib.rs"));
        assert!(awaited.holds("/w/app/.struo/out/dep/source/README.md"));
        assert!(awaited.holds("/private/w/app/.struo/out/dep/source"));
        assert!(!awaited.holds("/w/app/build.rs"));
        assert!(!awaited.holds("/w/apps/.struo/out/dep/source/README.md"));
        assert!(!awaited.holds("/elsewhere/.struo/out/dep/source/README.md"));
    }
}
