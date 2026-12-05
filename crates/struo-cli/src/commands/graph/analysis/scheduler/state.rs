use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};
use std::sync::Arc;

use anyhow::{Context, Result};
use rustc_hash::{FxHashMap, FxHashSet};
use struo_cas::Digest;
use struo_frontend::analysis::SharedProvider;
use struo_frontend::GraphTarget;

use super::ranking::critical_depths;
use super::{AvailableInput, BuildOutcome};

mod definition_inputs;
mod inputs;

pub(in super::super) struct DependencyInputs {
    pub providers: Vec<SharedProvider>,
    pub providers_by_role: BTreeMap<String, Vec<SharedProvider>>,
    pub action_digests: Vec<(String, Digest)>,
    pub available_inputs: BTreeMap<String, AvailableInput>,
    pub early_dependencies: bool,
}

pub(super) struct BuildState {
    remaining_deps: FxHashMap<String, usize>,
    dependents: FxHashMap<String, Vec<Arc<str>>>,
    critical_depths: FxHashMap<String, usize>,
    remaining_readers: FxHashMap<String, usize>,
    early: FxHashMap<String, super::super::pipeline::EarlyTarget>,
    incomplete_dependencies: FxHashSet<String>,
    released: FxHashMap<String, FxHashSet<Arc<str>>>,
    definition_inputs: Arc<definition_inputs::DefinitionInputs>,
    pub(super) ready: BinaryHeap<(usize, Reverse<String>)>,
    pub(super) outcomes: HashMap<String, BuildOutcome>,
    pub(super) completed: usize,
    pub(super) resources: Arc<struo_core::ResourcePool>,
}

impl BuildState {
    pub(super) fn new(
        targets: &HashMap<String, Arc<GraphTarget>>,
        reachable: &HashSet<String>,
        retained: &HashSet<String>,
        outcomes: HashMap<String, BuildOutcome>,
        resources: Arc<struo_core::ResourcePool>,
    ) -> Result<Self> {
        let mut dependents: FxHashMap<String, Vec<Arc<str>>> = reachable
            .iter()
            .map(|id| (id.clone(), Vec::new()))
            .collect();
        let mut remaining_deps = FxHashMap::default();
        for target_id in reachable {
            let target = targets
                .get(target_id)
                .with_context(|| format!("target `{target_id}` vanished from graph"))?;
            let label: Arc<str> = Arc::from(target_id.as_str());
            let mut dep_count = 0;
            for dep_id in target
                .dependency_ids()
                .filter(|dep_id| reachable.contains(*dep_id))
            {
                dep_count += usize::from(!outcomes.contains_key(dep_id));
                dependents
                    .get_mut(dep_id)
                    .expect("dependency is reachable")
                    .push(Arc::clone(&label));
            }
            remaining_deps.insert(target_id.clone(), dep_count);
        }

        let mut remaining_readers = dependents
            .iter()
            .map(|(target_id, deps)| (target_id.clone(), deps.len()))
            .collect::<FxHashMap<_, _>>();
        for target_id in retained {
            *remaining_readers.entry(target_id.clone()).or_default() += 1;
        }

        let critical_depths = critical_depths(reachable, &dependents)?;
        let ready = remaining_deps
            .iter()
            .filter(|(id, count)| **count == 0 && !outcomes.contains_key(*id))
            .map(|(target_id, _)| {
                (
                    critical_depths.get(target_id).copied().unwrap_or(1),
                    Reverse(target_id.clone()),
                )
            })
            .collect();

        Ok(Self {
            remaining_deps,
            dependents,
            critical_depths,
            remaining_readers,
            early: FxHashMap::default(),
            incomplete_dependencies: FxHashSet::default(),
            released: FxHashMap::default(),
            definition_inputs: definition_inputs::DefinitionInputs::new(
                targets.keys(),
                Arc::clone(&resources),
            ),
            resources,
            ready,
            completed: outcomes.len(),
            outcomes,
        })
    }

    pub(super) fn record_completion(
        &mut self,
        target_id: &str,
        outcome: BuildOutcome,
    ) -> Result<()> {
        self.early.remove(target_id);
        self.outcomes.insert(target_id.to_string(), outcome);
        self.completed += 1;
        self.release_dependents(target_id, None)
    }

    pub(super) fn record_early(
        &mut self,
        event: super::super::pipeline::EarlyTarget,
        eligible: &HashSet<String>,
    ) -> Result<()> {
        if self.outcomes.contains_key(&event.target_id) {
            return Ok(());
        }
        let target_id = event.target_id.clone();
        self.early.insert(target_id.clone(), event);
        self.release_dependents(&target_id, Some(eligible))
    }

    fn release_dependents(
        &mut self,
        target_id: &str,
        eligible: Option<&HashSet<String>>,
    ) -> Result<()> {
        let mut released = Vec::new();
        if let Some(next_targets) = self.dependents.get(target_id) {
            for next_id in next_targets {
                if eligible.is_some_and(|eligible| !eligible.contains(next_id.as_ref()))
                    || self
                        .released
                        .get(target_id)
                        .is_some_and(|released| released.contains(next_id))
                {
                    continue;
                }
                released.push(Arc::clone(next_id));
                let remaining = self
                    .remaining_deps
                    .get_mut(next_id.as_ref())
                    .with_context(|| format!("missing dependency count for `{next_id}`"))?;
                *remaining -= 1;
                if *remaining == 0 {
                    self.ready.push((
                        self.critical_depths
                            .get(next_id.as_ref())
                            .copied()
                            .unwrap_or(1),
                        Reverse(next_id.to_string()),
                    ));
                }
            }
        }
        if !released.is_empty() {
            self.released
                .entry(target_id.to_string())
                .or_default()
                .extend(released);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests;
