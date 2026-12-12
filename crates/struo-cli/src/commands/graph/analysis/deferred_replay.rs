use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use struo_cas::{ActionResult, CacheProvider, Digest};
use struo_frontend::analysis::{
    AnalysisEngine, AnalysisObservations, DeclaredAction, DeclaredActionOperation,
};
use struo_frontend::GraphTarget;

use super::cached_graph::{CachedGraph, MAX_BYTES, MEMORY_BYTES};
use super::{analysis_memo::current_executable_identity, BuildOutcome};

mod reader;
mod shared;
pub(crate) use reader::replay;
pub(super) use reader::{action_bundle_key_for_slot, settled_by_key, settled_with_cache};
pub(super) use shared::spellings;

pub(super) fn seed_key(
    engine: &AnalysisEngine,
    workspace: &Path,
    graph: &[GraphTarget],
) -> Option<String> {
    key(engine, workspace, graph)
}

const SCHEMA: &str = "struo.deferred-graph.v4";
/// The settled graph read-only commands replay.
const SETTLED: &str = "deferred-graph.json";
/// Progress toward it from builds that each settled only part of the graph.
/// Builds may start from it and settle remaining targets; read-only queries
/// never accept it.
const PARTIAL: &str = "deferred-graph.partial.json";

#[derive(Default)]
pub(super) struct ReplayState {
    key: String,
    shared: Option<shared::Slot>,
    loading: Mutex<Option<struo_frontend::LoadingInputs>>,
    observations: Mutex<HashMap<String, AnalysisObservations>>,
    extractions: Mutex<HashMap<String, Vec<DeclaredActionOperation>>>,
    evidence: Mutex<Option<Evidence>>,
}

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Evidence {
    #[serde(default)]
    resolution: Option<AnalysisObservations>,
    sources: BTreeMap<String, Digest>,
    observations: Vec<AnalysisObservations>,
    producers: HashSet<String>,
    /// The workspace paths the producers wrote. A checkout that reads this
    /// record before its own producers ran has none of them yet.
    #[serde(default)]
    outputs: BTreeSet<String>,
    extractions: Vec<DeclaredActionOperation>,
}

#[derive(Deserialize, Serialize)]
struct Snapshot {
    schema: String,
    key: String,
    #[serde(default)]
    loading: Option<struo_frontend::LoadingInputs>,
    graph: CachedGraph,
    evidence: Evidence,
}

fn key(engine: &AnalysisEngine, workspace: &Path, graph: &[GraphTarget]) -> Option<String> {
    let resources = struo_frontend::analysis::analysis_resource_pool();
    let _permit = resources.try_reserve_memory(MEMORY_BYTES)?;
    let identity = current_executable_identity()?;
    let mut graph = graph.iter().collect::<Vec<_>>();
    graph.sort_by(|a, b| a.label.id.cmp(&b.label.id));
    let first = engine.analysis_key(
        graph.first()?,
        workspace,
        &[],
        &BTreeMap::new(),
        "deferred-replay.v2",
        &identity,
    )?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(first.as_bytes());
    let mut writer = BufWriter::new(&mut hasher);
    serde_json::to_writer(&mut writer, &CachedGraph::encode(graph)).ok()?;
    writer.flush().ok()?;
    drop(writer);
    Some(hasher.finalize().to_hex().to_string())
}

impl ReplayState {
    pub(super) fn new(
        engine: &AnalysisEngine,
        workspace: &Path,
        cache_root: &Path,
        graph: &[GraphTarget],
    ) -> Option<Arc<Self>> {
        graph
            .iter()
            .any(|target| target.deferred.is_some())
            .then_some(())?;
        Some(Arc::new(Self {
            key: key(engine, workspace, graph)?,
            shared: shared::Slot::open(engine, workspace, cache_root, graph),
            loading: Mutex::default(),
            observations: Mutex::default(),
            extractions: Mutex::default(),
            evidence: Mutex::new(Some(Evidence::default())),
        }))
    }

    pub(super) fn record_loading(&self, loading: &struo_frontend::LoadingInputs) {
        *self.loading.lock().expect("definition loading lock") = Some(loading.clone());
    }

    /// Seed this session's evidence from a validated partial snapshot loaded
    /// before scheduling, so settling the remaining targets preserves all
    /// evidence from the already-settled portion.
    pub(super) fn seed_evidence(&self, prior: Evidence) {
        let mut slot = self.evidence.lock().expect("definition evidence lock");
        *slot = Some(match slot.take() {
            Some(current) => current.joined(&prior).unwrap_or(prior),
            None => prior,
        });
    }

    pub(super) fn record_resolution(&self, observations: &AnalysisObservations) {
        if let Some(evidence) = self
            .evidence
            .lock()
            .expect("definition evidence lock")
            .as_mut()
        {
            evidence.resolution = Some(observations.clone());
        }
    }

    pub(super) fn observe(
        &self,
        id: &str,
        observations: &AnalysisObservations,
        actions: &[DeclaredAction],
    ) {
        if actions.iter().any(|action| {
            action.inherit_parent_env
                || matches!(
                    action.operation,
                    Some(DeclaredActionOperation::ExpandActions { .. })
                )
        }) {
            *self.evidence.lock().expect("definition evidence lock") = None;
        }
        self.extractions
            .lock()
            .expect("definition extractions lock")
            .insert(
                id.to_owned(),
                actions
                    .iter()
                    .filter_map(|action| match &action.operation {
                        Some(operation @ DeclaredActionOperation::ExtractArchive { .. }) => {
                            Some(operation.clone())
                        }
                        _ => None,
                    })
                    .collect(),
            );
        self.observations
            .lock()
            .expect("definition observations lock")
            .insert(id.to_owned(), observations.clone());
    }

    pub(super) fn expanded(
        &self,
        producers: &[String],
        observations: AnalysisObservations,
        targets: &HashMap<String, Arc<GraphTarget>>,
        outcomes: &HashMap<String, BuildOutcome>,
    ) {
        let mut evidence = self.evidence.lock().expect("definition evidence lock");
        let Some(record) = evidence.as_mut() else {
            return;
        };
        let observed = self
            .observations
            .lock()
            .expect("definition observations lock");
        let extractions = self
            .extractions
            .lock()
            .expect("definition extractions lock");
        let mut pending = producers.to_vec();
        record.observations.push(observations);
        while let Some(id) = pending.pop() {
            if !record.producers.insert(id.clone()) {
                continue;
            }
            let Some((producer, outcome, observations)) = targets
                .get(&id)
                .zip(outcomes.get(&id))
                .zip(observed.get(&id))
                .map(|((a, b), c)| (a, b, c))
            else {
                *evidence = None;
                return;
            };
            // An uncached action's answer is evidence only when every path
            // it read was tracked; the replay asks the host about each again.
            let tracked =
                if super::has_uncached_actions(outcome.cache_state, &outcome.per_action_outcomes) {
                    let Some(reads) = outcome
                        .tracked_reads
                        .as_ref()
                        .filter(|reads| reads.is_complete())
                    else {
                        *evidence = None;
                        return;
                    };
                    Some(reads.clone())
                } else {
                    None
                };
            let Some(sources) = outcome.source_digests.as_ref() else {
                *evidence = None;
                return;
            };
            for (path, digest) in sources {
                if record
                    .sources
                    .insert(path.clone(), *digest)
                    .is_some_and(|old| old != *digest)
                {
                    *evidence = None;
                    return;
                }
            }
            record.observations.push(observations.clone());
            record.observations.extend(tracked);
            record.outputs.extend(outcome.outputs.iter().cloned());
            record
                .extractions
                .extend(extractions.get(&id).into_iter().flatten().cloned());
            pending.extend(producer.dependency_ids().cloned());
        }
    }

    pub(super) fn store(
        &self,
        workspace: &Path,
        targets: &HashMap<String, Arc<GraphTarget>>,
    ) -> Option<(Digest, Vec<u8>)> {
        if targets.values().any(|target| target.deferred.is_some()) {
            return None;
        }
        let evidence = self.evidence.lock().expect("definition evidence lock");
        let evidence = evidence.as_ref()?;
        self.write(workspace, targets.values().map(Arc::as_ref), evidence)
    }

    /// Store what this build settled when some targets are still deferred, by
    /// adding it to what an earlier build of the same derivation settled and
    /// stored. Builds that each settle a part, such as one per configuration,
    /// together leave the whole graph and the evidence of every producer
    /// behind it, which a read-only command then checks as one record.
    pub(super) fn finish(
        &self,
        engine: &AnalysisEngine,
        workspace: &Path,
        targets: &HashMap<String, Arc<GraphTarget>>,
    ) -> Option<(Digest, Vec<u8>)> {
        if !targets.values().any(|target| target.deferred.is_some()) {
            return None;
        }
        let evidence = self.evidence.lock().expect("definition evidence lock");
        let current = evidence.as_ref()?;
        let mut graph = targets
            .values()
            .map(|target| (target.label.id.as_str(), target.as_ref()))
            .collect::<BTreeMap<_, _>>();
        let prior = reader::prior(engine, workspace, &self.key);
        if prior.is_none() && reader::stores_other(workspace, &self.key) {
            return None;
        }
        let mut merged = None;
        if let Some((settled, earlier)) = &prior {
            for target in settled {
                match graph.get(target.label.id.as_str()) {
                    Some(own) if own.deferred.is_none() => {
                        if target.deferred.is_none() && *own != target {
                            return None;
                        }
                    }
                    Some(_) if target.deferred.is_some() => {}
                    _ => {
                        graph.insert(target.label.id.as_str(), target);
                    }
                }
            }
            let evidence = current.joined(earlier)?;
            merged = Some(evidence);
        }
        self.write(
            workspace,
            graph.into_values(),
            merged.as_ref().unwrap_or(current),
        )
    }

    fn write<'a>(
        &self,
        workspace: &Path,
        targets: impl Iterator<Item = &'a GraphTarget>,
        evidence: &Evidence,
    ) -> Option<(Digest, Vec<u8>)> {
        #[derive(Serialize)]
        struct SnapshotRef<'a> {
            schema: &'static str,
            key: &'a str,
            loading: &'a struo_frontend::LoadingInputs,
            graph: CachedGraph,
            evidence: &'a Evidence,
        }

        let resources = struo_frontend::analysis::analysis_resource_pool();
        let _permit = resources.try_reserve_memory(MEMORY_BYTES)?;
        let loading = self.loading.lock().expect("definition loading lock");
        let loading = loading.as_ref()?;
        if loading.validate_current().is_err() {
            return None;
        }
        evidence.resolution.as_ref()?;
        let mut graph = targets.collect::<Vec<_>>();
        graph.sort_by(|a, b| a.label.id.cmp(&b.label.id));
        let complete = graph.iter().all(|target| target.deferred.is_none());
        let record = SnapshotRef {
            schema: SCHEMA,
            key: &self.key,
            loading,
            graph: CachedGraph::encode(graph),
            evidence,
        };
        let result = (|| -> anyhow::Result<Option<(Digest, Vec<u8>)>> {
            let directory = workspace.join(".struo");
            let temporary = super::cache_record::stage_json(&directory, &record)?;
            anyhow::ensure!(
                temporary.as_file().metadata()?.len() <= MAX_BYTES,
                "deferred graph replay exceeds size limit"
            );
            let path = directory.join(if complete { SETTLED } else { PARTIAL });
            temporary.persist(&path)?;
            if complete {
                let _ = std::fs::remove_file(directory.join(PARTIAL));
            }
            let kind = if complete {
                shared::Kind::Complete
            } else {
                shared::Kind::Partial
            };
            let remote = self
                .shared
                .as_ref()
                .and_then(|shared| shared.store(kind, &std::fs::read(&path).ok()?, &self.key));
            Ok(remote)
        })();
        match result {
            Ok(remote) => remote,
            Err(error) => {
                tracing::debug!(%error, "could not persist deferred graph replay");
                None
            }
        }
    }
}

/// Publish a folded snapshot (or per-step expansion payload) to the remote
/// cache under `key`. Best-effort: a remote cache error never fails the build.
pub(super) async fn publish_remote(cache: CacheProvider, key: Digest, folded: Vec<u8>) {
    if !cache.has_remote() || folded.len() as u64 > MAX_BYTES {
        return;
    }
    let result = async {
        let blob = cache.put_blob(&folded).await?;
        let record = ActionResult {
            exit_code: 0,
            stdout: Some(blob),
            stderr: None,
            outputs: BTreeMap::new(),
        };
        cache.put_action_result(&key, &record).await
    }
    .await;
    if let Err(error) = result {
        tracing::debug!(%key, %error, "could not publish resolution record to remote cache");
    }
}

impl Evidence {
    /// This build's evidence with an earlier build's added, or `None` when
    /// the two read one source with different content.
    fn joined(&self, earlier: &Self) -> Option<Self> {
        let mut sources = earlier.sources.clone();
        for (path, digest) in &self.sources {
            if sources
                .insert(path.clone(), *digest)
                .is_some_and(|old| old != *digest)
            {
                return None;
            }
        }
        let mut producers = earlier.producers.clone();
        producers.extend(self.producers.iter().cloned());
        let mut outputs = earlier.outputs.clone();
        outputs.extend(self.outputs.iter().cloned());
        // Repeated builds bring the same answers again; each is kept once so
        // the record does not grow with every build.
        let mut observations = Vec::new();
        for entry in earlier
            .observations
            .iter()
            .chain(earlier.resolution.as_ref())
            .chain(&self.observations)
        {
            if !observations.contains(entry) {
                observations.push(entry.clone());
            }
        }
        let mut extractions = Vec::new();
        for operation in earlier.extractions.iter().chain(&self.extractions) {
            if !extractions.contains(operation) {
                extractions.push(operation.clone());
            }
        }
        Some(Self {
            resolution: self
                .resolution
                .clone()
                .or_else(|| earlier.resolution.clone()),
            sources,
            observations,
            producers,
            outputs,
            extractions,
        })
    }
}
