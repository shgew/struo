use std::collections::{BTreeMap, HashMap, HashSet};

use struo_frontend::analysis::ExpandedGraph;
use struo_frontend::deferred_graph::DeferredExpansion;

use super::{
    build_one, materialize_completed, Arc, BuildOutcome, BuildScheduler, BuildState, Context,
    GraphTarget, JoinSet, Ordering, Result, Reverse,
};

enum Completion {
    Built(String, Box<BuildOutcome>),
    Expanded(Arc<GraphTarget>, ExpandedGraph),
}

struct DeferredState {
    targets: HashMap<String, Arc<GraphTarget>>,
    reachable: HashSet<String>,
    builds: BuildState,
    active: HashSet<String>,
    expanded: HashMap<String, DeferredExpansion>,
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
                Completion::Expanded(target, result) => {
                    state.apply_expansion(&self, &target, result)?;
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
            let result = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let mut inputs =
                    super::deferred_inputs::gather(&workspace, &deferred_target, &outputs)?;
                inputs["digests"] = serde_json::to_value(digests)?;
                super::deferred_cache::evaluate(
                    &engine,
                    &memo,
                    &workspace,
                    &deferred_target,
                    &inputs,
                )
            })
            .await??;
            Ok(Completion::Expanded(target, result))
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
        self.expanded
            .insert(key.clone(), expansion.as_ref().clone());
        anyhow::ensure!(
            self.targets.len() <= 100_000,
            "deferred graph exceeds 100000 targets"
        );
        validate_keys(&self.targets)?;
        if let Some(replay) = &scheduler.context.replay {
            replay.store(&scheduler.context.workspace, &self.targets);
        }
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
            .insert(key, expansion.as_ref().clone());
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
        for mut emitted in emitted_targets {
            let id = emitted.label.id.clone();
            if let Some(request) = emitted.deferred.as_deref() {
                if let Some(completed) = self.expanded.get(&request.id()) {
                    anyhow::ensure!(
                        request == completed,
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
                    previous.deferred.as_deref() == Some(expansion.as_ref()),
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

fn validate_keys(targets: &HashMap<String, Arc<GraphTarget>>) -> Result<()> {
    let mut keys = HashMap::new();
    for target in targets.values() {
        let Some(expansion) = target.deferred.as_deref() else {
            continue;
        };
        if let Some(previous) = keys.insert(expansion.id(), expansion) {
            anyhow::ensure!(
                previous == expansion,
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
