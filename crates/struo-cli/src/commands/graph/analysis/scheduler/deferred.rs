use std::collections::{BTreeMap, HashMap, HashSet};

use super::{
    build_one, materialize_completed, Arc, BuildOutcome, BuildScheduler, BuildState, Context,
    GraphTarget, JoinSet, Ordering, Result, Reverse,
};

enum Completion {
    Built(String, BuildOutcome),
    Expanded(Arc<GraphTarget>, struo_frontend::analysis::ExpandedGraph),
}

impl BuildScheduler<'_> {
    pub(super) async fn run_deferred(self) -> Result<HashMap<String, BuildOutcome>> {
        let mut targets = self.targets.clone();
        let mut reachable = self.reachable.clone();
        extend_reachable(
            &targets,
            &mut reachable,
            &self.context.analyzer,
            !self.resolve_only,
        )?;
        let mut state = BuildState::new(&targets, &reachable, &reachable)?;
        for (id, outcome) in &self.completed {
            state.record_completion(id, outcome.clone())?;
        }
        let mut running = JoinSet::<Result<Completion>>::new();
        let mut active = HashSet::new();
        let mut expanded = self
            .context
            .completed_expansions
            .lock()
            .expect("completed expansions lock")
            .clone();
        let mut expanding = HashSet::new();
        validate_keys(&targets)?;
        loop {
            if self.resolve_only
                && targets
                    .get(self.root_id)
                    .is_some_and(|target| target.deferred.is_none())
            {
                return Ok(state.outcomes);
            }
            while running.len() < self.max_in_flight {
                let Some((_, Reverse(target_id))) = state.ready.pop() else {
                    break;
                };
                if active.contains(&target_id) || state.outcomes.contains_key(&target_id) {
                    continue;
                }
                let target =
                    Arc::clone(targets.get(&target_id).context("missing deferred target")?);
                if let Some(expansion) = target.deferred.as_ref() {
                    let key = expansion.id();
                    if !expanding.insert(key.clone()) {
                        continue;
                    }
                    anyhow::ensure!(
                        expanded.len() + expanding.len() <= 1024,
                        "deferred graph exceeds its budget of 1024 total expansion requests (completed and in flight), not recursion depth"
                    );
                    anyhow::ensure!(
                        !expanded.contains_key(&key),
                        "deferred expansion `{key}` repeated without fulfilling its promises; use a new key for a convergence round"
                    );
                    validate_keys(&targets)?;
                    let outputs = expansion
                        .request
                        .after
                        .iter()
                        .map(|id| {
                            let outcome = state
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
                            let outcome = &state.outcomes[id];
                            (id.clone(), outcome.result.outputs.clone())
                        })
                        .collect::<BTreeMap<_, _>>();
                    let engine = self.context.analyzer.clone();
                    let memo = self.context.analysis_memo.clone();
                    let workspace = self.context.workspace.clone();
                    let deferred_target = target.clone();
                    let resources = self.context.resources.clone();
                    let producers = self.context.producers.clone();
                    running.spawn(async move {
                        producers.ensure_memory_admission(
                            &resources,
                            &struo_core::ResourceRequest::new(
                                1,
                                super::deferred_inputs::MEMORY_BYTES,
                            ),
                        )?;
                        let permit = resources
                            .acquire_required(struo_core::ResourceRequest::new(
                                1,
                                super::deferred_inputs::MEMORY_BYTES,
                            ))
                            .await?;
                        let result = tokio::task::spawn_blocking(move || {
                            let _permit = permit;
                            let mut inputs = super::deferred_inputs::gather(
                                &workspace,
                                &deferred_target,
                                outputs,
                            )?;
                            inputs["digests"] = serde_json::to_value(digests)?;
                            super::deferred_cache::evaluate(
                                &engine,
                                &memo,
                                &workspace,
                                &deferred_target,
                                inputs,
                            )
                        })
                        .await??;
                        Ok(Completion::Expanded(target, result))
                    });
                    continue;
                }
                let inputs = state.dependency_inputs(&target, &reachable)?;
                active.insert(target_id.clone());
                let context = self.context.clone();
                running.spawn(async move {
                    let (id, outcome) = build_one(context.clone(), target, inputs).await?;
                    materialize_completed(&context, &id, &outcome).await?;
                    Ok(Completion::Built(id, outcome))
                });
            }
            if state.completed == reachable.len() {
                return Ok(state.outcomes);
            }
            let joined = running
                .join_next()
                .await
                .context("cyclic or unresolved deferred graph promises")?;
            match joined.context("joining deferred graph task")?? {
                Completion::Built(id, outcome) => {
                    active.remove(&id);
                    if super::super::has_uncached_actions(
                        outcome.cache_state,
                        &outcome.per_action_outcomes,
                    ) {
                        self.uncached_work.store(true, Ordering::Relaxed);
                    }
                    state.record_completion(&id, outcome)?;
                }
                Completion::Expanded(target, result) => {
                    let expansion = target
                        .deferred
                        .as_ref()
                        .context("missing deferred request")?;
                    let key = expansion.id();
                    expanding.remove(&key);
                    if let Some(replay) = &self.context.replay {
                        replay.expanded(&target, result.observations, &targets, &state.outcomes);
                    }
                    let mut additions = HashMap::new();
                    let mut candidate = targets.clone();
                    for mut emitted in result.targets {
                        let id = emitted.label.id.clone();
                        if let Some(request) = emitted.deferred.as_deref() {
                            if let Some(completed) = expanded.get(&request.id()) {
                                anyhow::ensure!(
                                    request == completed,
                                    "conflicting expansion key `{}`; converge requests before publishing targets",
                                    request.id()
                                );
                                anyhow::ensure!(
                                    targets.contains_key(&id),
                                    "completed expansion lost promised target `{id}`"
                                );
                                continue;
                            }
                        }
                        if let Some(previous) = targets.get(&id) {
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
                                !active.contains(&id) && !state.outcomes.contains_key(&id),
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
                    let mut next_reachable = reachable.clone();
                    extend_reachable(
                        &candidate,
                        &mut next_reachable,
                        &self.context.analyzer,
                        !self.resolve_only,
                    )?;
                    let graph = candidate
                        .values()
                        .map(|target| target.as_ref().clone())
                        .collect::<Vec<_>>();
                    if let Some(diagnostic) = self
                        .context
                        .analyzer
                        .validate_graph(&self.context.workspace, &graph)
                        .into_iter()
                        .find(|diagnostic| {
                            diagnostic.target.as_ref().is_none_or(|id| {
                                next_reachable.contains(id) || additions.contains_key(id)
                            })
                        })
                    {
                        return Err(struo_frontend::analysis::AnalysisFailure { diagnostic }.into());
                    }
                    targets = candidate;
                    expanded.insert(key.clone(), expansion.as_ref().clone());
                    anyhow::ensure!(
                        targets.len() <= 100_000,
                        "deferred graph exceeds 100000 targets"
                    );
                    validate_keys(&targets)?;
                    if let Some(replay) = &self.context.replay {
                        replay.store(&self.context.workspace, &targets);
                    }
                    reachable = next_reachable;
                    let previous = std::mem::take(&mut state.outcomes);
                    state = BuildState::new(&targets, &reachable, &reachable)?;
                    for (id, outcome) in previous {
                        state.record_completion(&id, outcome)?;
                    }
                    self.context
                        .resolved_targets
                        .lock()
                        .expect("resolved graph lock")
                        .extend(additions);
                    self.context
                        .completed_expansions
                        .lock()
                        .expect("completed expansions lock")
                        .insert(key, expansion.as_ref().clone());
                }
            }
        }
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
