use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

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
            let (graph, _) = validate(engine, workspace, snapshot, Producers::Awaited, false)?;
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

/// The stored settled graph, or the first reason it no longer answers `seed`.
fn read_settled(
    engine: &AnalysisEngine,
    workspace: &Path,
    seed: &[GraphTarget],
) -> Result<Vec<GraphTarget>, &'static str> {
    let key = key(engine, workspace, seed).ok_or("stored graph settled another derivation")?;
    read(engine, workspace, super::SETTLED, &key, false).map(|(graph, _)| graph)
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
    read(engine, workspace, super::PARTIAL, key, true).ok()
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
) -> Result<(Vec<GraphTarget>, Evidence), &'static str> {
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
    let snapshot: Snapshot =
        serde_json::from_slice(&text).map_err(|_| "stored graph is unreadable")?;
    drop(text);
    if snapshot.schema != SCHEMA {
        return Err("stored graph has another schema");
    }
    if snapshot.key != key {
        return Err("stored graph settled another derivation");
    }
    validate(engine, workspace, snapshot, Producers::Ran, partial)
}

/// The graph `snapshot` holds, or the first reason it does not describe
/// `workspace` as it is now.
fn validate(
    engine: &AnalysisEngine,
    workspace: &Path,
    snapshot: Snapshot,
    producers: Producers,
    partial: bool,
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
    for observations in std::iter::once(
        snapshot
            .evidence
            .resolution
            .as_ref()
            .ok_or("stored graph has no resolution evidence")?,
    )
    .chain(&snapshot.evidence.observations)
    {
        if observations
            .entries()
            .iter()
            .any(|entry| matches!(entry, Observation::Command { .. }))
        {
            return Err("resolution observed a command");
        }
        let asked;
        let observations = if awaited.is_empty() {
            observations
        } else {
            asked = observations
                .retaining(|entry| !entry.path().is_some_and(|path| awaited.holds(path)));
            &asked
        };
        if let Some(stale) = engine.first_stale_observation(
            workspace,
            observations,
            CommandPolicy::TrustDeclaredInputs,
            &UnchangedWorkspace::Unknown,
        ) {
            tracing::debug!(%stale, "stored graph observation no longer holds");
            return Err("host observations changed");
        }
    }
    if !engine
        .validate_graph_awaiting(workspace, &graph, &|source| awaited.produces(source))
        .is_empty()
    {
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
