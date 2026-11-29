use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, BufWriter, Write};

use serde::Serialize;
use struo_cas::Digest;
use struo_core::ResourcePermit;
use struo_frontend::analysis::ExpandedGraph;
use struo_frontend::deferred_graph::DeferredExpansion;

use super::{
    build_one, materialize_completed, Arc, BuildOutcome, BuildScheduler, BuildState, Context,
    GraphTarget, JoinSet, Ordering, Result, Reverse,
};

enum Completion {
    Built(String, Box<BuildOutcome>),
    Expanded(Arc<GraphTarget>, ExpandedGraph, ResourcePermit),
}

struct DeferredState {
    targets: HashMap<String, Arc<GraphTarget>>,
    reachable: HashSet<String>,
    builds: BuildState,
    active: HashSet<String>,
    expanded: HashMap<String, Digest>,
    expanding: HashSet<String>,
}

impl BuildScheduler<'_> {
    pub(super) async fn run_deferred(self) -> Result<HashMap<String, BuildOutcome>> {
        let targets = self.targets.clone();
        let mut reachable = self.reachable.clone();
        extend_reachable(
            &targets,
            &mut reachable,
            &self.context.analyzer,
            !self.resolve_only,
        )?;
        let mut builds = BuildState::new(&targets, &reachable, &reachable)?;
        for (id, outcome) in &self.completed {
            builds.record_completion(id, outcome.clone())?;
        }
        let mut running = JoinSet::<Result<Completion>>::new();
        let mut state = DeferredState {
            targets,
            reachable,
            builds,
            active: HashSet::new(),
            expanded: self
                .context
                .completed_expansions
                .lock()
                .expect("completed expansions lock")
                .clone(),
            expanding: HashSet::new(),
        };
        validate_keys(&state.targets)?;
        loop {
            if self.resolve_only
                && state
                    .targets
                    .get(self.root_id)
                    .is_some_and(|target| target.deferred.is_none())
            {
                return Ok(state.builds.outcomes);
            }
            state.schedule_ready(&self, &mut running)?;
            if state.builds.completed == state.reachable.len() {
                return Ok(state.builds.outcomes);
            }
            let joined = running
                .join_next()
                .await
                .context("cyclic or unresolved deferred graph promises")?;
            match joined.context("joining deferred graph task")?? {
                Completion::Built(id, outcome) => {
                    state.active.remove(&id);
                    if super::super::has_uncached_actions(
                        outcome.cache_state,
                        &outcome.per_action_outcomes,
                    ) {
                        self.uncached_work.store(true, Ordering::Relaxed);
                    }
                    state.builds.record_completion(&id, *outcome)?;
                }
                Completion::Expanded(target, result, permit) => {
                    state.apply_expansion(&self, &target, result)?;
                    drop(permit);
                    if let Some(replay) = &self.context.replay {
                        replay.store(&self.context.workspace, &state.targets);
                    }
                }
            }
        }
    }
}

impl DeferredState {
    fn schedule_ready(
        &mut self,
        scheduler: &BuildScheduler<'_>,
        running: &mut JoinSet<Result<Completion>>,
    ) -> Result<()> {
        while running.len() < scheduler.max_in_flight {
            let Some((_, Reverse(target_id))) = self.builds.ready.pop() else {
                break;
            };
            if self.active.contains(&target_id) || self.builds.outcomes.contains_key(&target_id) {
                continue;
            }
            let target = Arc::clone(
                self.targets
                    .get(&target_id)
                    .context("missing deferred target")?,
            );
            if target.deferred.is_some() {
                self.schedule_expansion(scheduler, target, running)?;
                continue;
            }
            let inputs = self.builds.dependency_inputs(&target, &self.reachable)?;
            self.active.insert(target_id.clone());
            let context = scheduler.context.clone();
            running.spawn(async move {
                let (id, outcome) = build_one(context.clone(), target, inputs).await?;
                materialize_completed(&context, &id, &outcome).await?;
                Ok(Completion::Built(id, Box::new(outcome)))
            });
        }
        Ok(())
    }

    fn schedule_expansion(
        &mut self,
        scheduler: &BuildScheduler<'_>,
        target: Arc<GraphTarget>,
        running: &mut JoinSet<Result<Completion>>,
    ) -> Result<()> {
        let expansion = target
            .deferred
            .as_ref()
            .context("missing deferred request")?;
        let key = expansion.id();
        if !self.expanding.insert(key.clone()) {
            return Ok(());
        }
        anyhow::ensure!(
            self.expanded.len() + self.expanding.len() <= 1024,
            "deferred graph exceeds its budget of 1024 total expansion requests (completed and in flight), not recursion depth"
        );
        anyhow::ensure!(
            !self.expanded.contains_key(&key),
            "deferred expansion `{key}` repeated without fulfilling its promises; use a new key for a convergence round"
        );
        validate_keys(&self.targets)?;
        let outputs = expansion
            .request
            .after
            .iter()
            .map(|id| {
                let outcome = self
                    .builds
                    .outcomes
                    .get(id)
                    .with_context(|| format!("missing completed producer `{id}`"))?;
                Ok((id.clone(), outcome.outputs.clone()))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let digests = expansion
            .request
            .after
            .iter()
            .map(|id| {
                let outcome = &self.builds.outcomes[id];
                (id.clone(), outcome.result.outputs.clone())
            })
            .collect::<BTreeMap<_, _>>();
        let engine = scheduler.context.analyzer.clone();
        let memo = scheduler.context.analysis_memo.clone();
        let workspace = scheduler.context.workspace.clone();
        let deferred_target = target.clone();
        let resources = scheduler.context.resources.clone();
        let producers = scheduler.context.producers.clone();
        running.spawn(async move {
            producers.ensure_memory_admission(
                &resources,
                &struo_core::ResourceRequest::new(1, super::deferred_inputs::MEMORY_BYTES),
            )?;
            let permit = resources
                .acquire_required(struo_core::ResourceRequest::new(
                    1,
                    super::deferred_inputs::MEMORY_BYTES,
                ))
                .await?;
            let (result, permit) = tokio::task::spawn_blocking(move || -> Result<_> {
                let mut inputs =
                    super::deferred_inputs::gather(&workspace, &deferred_target, &outputs)?;
                inputs["digests"] = serde_json::to_value(digests)?;
                let result = super::deferred_cache::evaluate(
                    &engine,
                    &memo,
                    &workspace,
                    &deferred_target,
                    &inputs,
                )?;
                Ok((result, permit))
            })
            .await??;
            Ok(Completion::Expanded(target, result, permit))
        });
        Ok(())
    }

    fn apply_expansion(
        &mut self,
        scheduler: &BuildScheduler<'_>,
        target: &GraphTarget,
        result: ExpandedGraph,
    ) -> Result<()> {
        let expansion = target
            .deferred
            .as_ref()
            .context("missing deferred request")?;
        let key = expansion.id();
        let fingerprint = expansion_fingerprint(expansion)?;
        self.expanding.remove(&key);
        if let Some(replay) = &scheduler.context.replay {
            replay.expanded(
                target,
                result.observations,
                &self.targets,
                &self.builds.outcomes,
            );
        }
        let mut candidate = self.targets.clone();
        let additions = self.expansion_additions(target, result.targets, &mut candidate)?;
        let mut next_reachable = self.reachable.clone();
        extend_reachable(
            &candidate,
            &mut next_reachable,
            &scheduler.context.analyzer,
            !scheduler.resolve_only,
        )?;
        let graph = candidate
            .values()
            .map(|target| target.as_ref().clone())
            .collect::<Vec<_>>();
        if let Some(diagnostic) = scheduler
            .context
            .analyzer
            .validate_graph(&scheduler.context.workspace, &graph)
            .into_iter()
            .find(|diagnostic| {
                diagnostic
                    .target
                    .as_ref()
                    .is_none_or(|id| next_reachable.contains(id) || additions.contains_key(id))
            })
        {
            return Err(struo_frontend::analysis::AnalysisFailure { diagnostic }.into());
        }
        self.targets = candidate;
        self.expanded.insert(key.clone(), fingerprint);
        anyhow::ensure!(
            self.targets.len() <= 100_000,
            "deferred graph exceeds 100000 targets"
        );
        validate_keys(&self.targets)?;
        self.reachable = next_reachable;
        let previous = std::mem::take(&mut self.builds.outcomes);
        self.builds = BuildState::new(&self.targets, &self.reachable, &self.reachable)?;
        for (id, outcome) in previous {
            self.builds.record_completion(&id, outcome)?;
        }
        scheduler
            .context
            .resolved_targets
            .lock()
            .expect("resolved graph lock")
            .extend(additions);
        scheduler
            .context
            .completed_expansions
            .lock()
            .expect("completed expansions lock")
            .insert(key, fingerprint);
        Ok(())
    }

    fn expansion_additions(
        &self,
        target: &GraphTarget,
        emitted_targets: Vec<GraphTarget>,
        candidate: &mut HashMap<String, Arc<GraphTarget>>,
    ) -> Result<HashMap<String, Arc<GraphTarget>>> {
        let expansion = target
            .deferred
            .as_ref()
            .context("missing deferred request")?;
        let key = expansion.id();
        let mut additions = HashMap::new();
        let mut fingerprints = HashMap::new();
        for mut emitted in emitted_targets {
            let id = emitted.label.id.clone();
            if let Some(request) = emitted.deferred.as_deref() {
                if let Some(completed) = self.expanded.get(&request.id()) {
                    let fingerprint = match fingerprints.entry(std::ptr::from_ref(request)) {
                        std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                        std::collections::hash_map::Entry::Vacant(entry) => {
                            *entry.insert(expansion_fingerprint(request)?)
                        }
                    };
                    anyhow::ensure!(
                        fingerprint == *completed,
                        "conflicting expansion key `{}`; converge requests before publishing targets",
                        request.id()
                    );
                    anyhow::ensure!(
                        self.targets.contains_key(&id),
                        "completed expansion lost promised target `{id}`"
                    );
                    continue;
                }
            }
            if let Some(previous) = self.targets.get(&id) {
                let mut declaration = previous.as_ref().clone();
                declaration.definition_deps.clear();
                if declaration == emitted {
                    continue;
                }
                anyhow::ensure!(
                    previous
                        .deferred
                        .as_deref()
                        .is_some_and(|previous| same_expansion(previous, expansion)),
                    "deferred expansion `{key}` conflicts with existing target `{id}`"
                );
                anyhow::ensure!(
                    !self.active.contains(&id) && !self.builds.outcomes.contains_key(&id),
                    "deferred expansion `{key}` cannot change started target `{id}`"
                );
            }
            for dependency in target
                .definition_deps
                .iter()
                .chain(&expansion.request.after)
            {
                if !emitted.dependency_ids().any(|id| id == dependency) {
                    emitted.definition_deps.push(dependency.clone());
                }
            }
            emitted.definition_deps.sort();
            emitted.definition_deps.dedup();
            let emitted = Arc::new(emitted);
            additions.insert(id.clone(), emitted.clone());
            candidate.insert(id, emitted);
        }
        Ok(additions)
    }
}

fn expansion_fingerprint(expansion: &DeferredExpansion) -> Result<Digest> {
    struct EqualFloats;
    impl serde_json::ser::Formatter for EqualFloats {
        fn write_f64<W: Write + ?Sized>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
            serde_json::ser::CompactFormatter
                .write_f64(writer, if value == 0.0 { 0.0 } else { value })
        }
    }

    struct CanonicalArgs<'a>(&'a serde_json::Value);
    impl Serialize for CanonicalArgs<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            use serde::ser::{SerializeMap, SerializeSeq};
            match self.0 {
                serde_json::Value::Object(map) => {
                    let mut entries = map.iter().collect::<Vec<_>>();
                    entries.sort_unstable_by_key(|(key, _)| *key);
                    let mut map = serializer.serialize_map(Some(entries.len()))?;
                    for (key, value) in entries {
                        map.serialize_entry(key, &Self(value))?;
                    }
                    map.end()
                }
                serde_json::Value::Array(items) => {
                    let mut seq = serializer.serialize_seq(Some(items.len()))?;
                    for item in items {
                        seq.serialize_element(&Self(item))?;
                    }
                    seq.end()
                }
                value => value.serialize(serializer),
            }
        }
    }

    let request = &expansion.request;
    let struo_frontend::deferred_graph::DeferredGraph {
        key,
        after,
        implementation,
        promises,
        build_deps,
        selectors,
        args,
        read,
    } = request;
    let mut hasher = blake3::Hasher::new();
    let mut writer = BufWriter::with_capacity(16 * 1024, &mut hasher);
    (
        &expansion.owner,
        key,
        after,
        implementation,
        promises,
        build_deps,
        selectors,
        CanonicalArgs(args),
        read,
    )
        .serialize(&mut serde_json::Serializer::with_formatter(
            &mut writer,
            EqualFloats,
        ))?;
    writer.flush()?;
    drop(writer);
    Ok(Digest::from_bytes(*hasher.finalize().as_bytes()))
}

fn same_expansion(left: &DeferredExpansion, right: &DeferredExpansion) -> bool {
    std::ptr::eq(left, right) || left == right
}

fn validate_keys(targets: &HashMap<String, Arc<GraphTarget>>) -> Result<()> {
    let mut keys = HashMap::new();
    for target in targets.values() {
        let Some(expansion) = target.deferred.as_deref() else {
            continue;
        };
        if let Some(previous) = keys.insert(expansion.id(), expansion) {
            anyhow::ensure!(
                same_expansion(previous, expansion),
                "conflicting expansion key `{}`; converge requests before publishing targets",
                expansion.id()
            );
        }
    }
    Ok(())
}

fn extend_reachable(
    targets: &HashMap<String, Arc<GraphTarget>>,
    reachable: &mut HashSet<String>,
    analyzer: &struo_frontend::analysis::AnalysisEngine,
    include_build_deps: bool,
) -> Result<()> {
    let mut pending = reachable.iter().cloned().collect::<Vec<_>>();
    while let Some(id) = pending.pop() {
        let target = targets
            .get(&id)
            .with_context(|| format!("unresolved promised target `{id}`"))?;
        super::super::ensure_graph_target_valid(target)?;
        let build_deps = target
            .deferred
            .as_deref()
            .filter(|_| include_build_deps)
            .and_then(|expansion| expansion.request.build_deps.get(&target.label.name))
            .into_iter()
            .flatten();
        for dependency in target.dependency_ids().chain(build_deps) {
            let target = targets.get(dependency).with_context(|| {
                format!("unresolved promised target `{dependency}` required by `{id}`")
            })?;
            if (target.deferred.is_some() || analyzer.target_kind_has_impl(&target.kind))
                && reachable.insert(dependency.clone())
            {
                pending.push(dependency.clone());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_expansion_keys_allow_shared_or_equal_requests_but_reject_conflicts() {
        let request: DeferredExpansion = serde_json::from_value(serde_json::json!({
            "owner": {"package": "", "name": "owner", "id": "owner"},
            "request": {"key": "discover", "after": [], "implementation": "discover",
                "promises": {"a": "product", "b": "product"}, "args": {"source": "original"}}
        }))
        .unwrap();
        let target = |name: &str, request: Arc<DeferredExpansion>| {
            let mut target: GraphTarget = serde_json::from_value(serde_json::json!({
                "label": {"package": "", "name": name, "id": name},
                "kind": "product", "capabilities": []
            }))
            .unwrap();
            target.deferred = Some(request);
            Arc::new(target)
        };
        let shared = Arc::new(request.clone());
        let mut targets = HashMap::from([
            ("a".into(), target("a", shared.clone())),
            ("b".into(), target("b", shared)),
        ]);
        validate_keys(&targets).unwrap();
        targets.insert("b".into(), target("b", Arc::new(request.clone())));
        validate_keys(&targets).unwrap();
        let mut changed = request;
        changed.request.args["source"] = "changed".into();
        targets.insert("b".into(), target("b", Arc::new(changed)));
        assert!(validate_keys(&targets)
            .unwrap_err()
            .to_string()
            .contains("conflicting expansion key"));
    }

    #[test]
    fn completed_request_fingerprint_preserves_structural_equality() {
        let reference: DeferredExpansion = serde_json::from_value(serde_json::json!({
            "owner": {"package": "", "name": "owner", "id": "owner"},
            "request": {
                "key": "discover", "after": [], "implementation": "discover",
                "promises": {"result": "product"},
                "args": {"array": [{"left": 7, "right": 0.0}, 2]}
            }
        }))
        .unwrap();
        for args in [
            serde_json::json!({"array": [{"right": -0.0, "left": 7}, 2]}),
            serde_json::json!({"array": [2, {"right": 0.0, "left": 7}]}),
            serde_json::json!({"array": [{"right": 0, "left": 7}, 2]}),
        ] {
            let mut other = reference.clone();
            other.request.args = args;
            assert_eq!(
                reference == other,
                expansion_fingerprint(&reference).unwrap()
                    == expansion_fingerprint(&other).unwrap()
            );
        }
        let mut other = reference.clone();
        other
            .request
            .read
            .insert("producer".into(), vec!["data".into()]);
        assert_ne!(
            expansion_fingerprint(&reference).unwrap(),
            expansion_fingerprint(&other).unwrap()
        );
        other = reference.clone();
        other
            .request
            .build_deps
            .insert("result".into(), vec!["dependency".into()]);
        assert_ne!(
            expansion_fingerprint(&reference).unwrap(),
            expansion_fingerprint(&other).unwrap()
        );
    }
}
