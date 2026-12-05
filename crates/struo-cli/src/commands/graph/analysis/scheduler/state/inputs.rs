use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use anyhow::{Context, Result};
use rustc_hash::FxHashMap;
use struo_cas::Digest;
use struo_frontend::analysis::SharedProvider;
use struo_frontend::GraphTarget;

use super::{AvailableInput, BuildState, DependencyInputs};

impl BuildState {
    pub(in super::super) fn dependency_inputs(
        &mut self,
        target: &GraphTarget,
        reachable: &HashSet<String>,
    ) -> Result<DependencyInputs> {
        let early_dependencies = target
            .dependency_ids()
            .any(|id| self.early.contains_key(id) || self.incomplete_dependencies.contains(id));
        if early_dependencies {
            self.incomplete_dependencies.insert(target.label.id.clone());
        }
        let mut providers = Vec::new();
        let mut providers_by_role = BTreeMap::new();
        let mut action_digests = Vec::new();
        let mut available_inputs = FxHashMap::default();
        for dep_id in target
            .deps
            .iter()
            .filter(|dep_id| reachable.contains(*dep_id))
        {
            let (provider, digest) = self.read_dependency(dep_id, Some(&mut available_inputs))?;
            providers.push(provider);
            action_digests.push((dep_id.clone(), digest));
        }
        for (role, dep_ids) in &target.dependency_edges {
            let mut role_providers = Vec::new();
            for dep_id in dep_ids.iter().filter(|dep_id| reachable.contains(*dep_id)) {
                let (provider, digest) =
                    self.read_dependency(dep_id, Some(&mut available_inputs))?;
                role_providers.push(provider);
                action_digests.push((dep_id.clone(), digest));
            }
            providers_by_role.insert(role.clone(), role_providers);
        }
        let cache = Arc::clone(&self.definition_inputs);
        let definition_ids: Vec<_> = target
            .definition_deps
            .iter()
            .filter(|id| reachable.contains(*id))
            .cloned()
            .collect();
        let cached = (!early_dependencies && !definition_ids.is_empty())
            .then(|| cache.get(&definition_ids))
            .flatten();
        let mut definition_inputs: BTreeMap<_, _> = if let Some(entry) = cached {
            for id in definition_ids {
                let (_, digest) = self.read_dependency(&id, None)?;
                action_digests.push((id, digest));
            }
            entry.inputs.iter().cloned().collect()
        } else {
            let mut definition_inputs = FxHashMap::default();
            for ids in cache.groups(definition_ids.iter()) {
                if early_dependencies {
                    for id in ids {
                        let (_, digest) =
                            self.read_dependency(&id, Some(&mut definition_inputs))?;
                        action_digests.push((id, digest));
                    }
                } else if let Some(entry) = cache.get(&ids) {
                    for id in ids {
                        let (_, digest) = self.read_dependency(&id, None)?;
                        action_digests.push((id, digest));
                    }
                    definition_inputs
                        .reserve(entry.inputs.len().saturating_sub(definition_inputs.len()));
                    for (path, input) in &entry.inputs {
                        if let Some(previous) = definition_inputs.get_mut(path) {
                            *previous = *input;
                        } else {
                            definition_inputs.insert(path.clone(), *input);
                        }
                    }
                } else {
                    let mut inputs = FxHashMap::default();
                    for id in &ids {
                        let (_, digest) = self.read_dependency(id, Some(&mut inputs))?;
                        action_digests.push((id.clone(), digest));
                    }
                    let inputs = inputs.into_iter().collect();
                    cache.store(ids, &inputs);
                    definition_inputs.extend(inputs);
                }
            }
            let definition_inputs = definition_inputs.into_iter().collect();
            if !early_dependencies && !definition_ids.is_empty() {
                cache.store(definition_ids, &definition_inputs);
            }
            definition_inputs
        };
        let available_inputs = if definition_inputs.is_empty() {
            available_inputs.into_iter().collect()
        } else {
            for (path, input) in available_inputs {
                definition_inputs.entry(path).or_insert(input);
            }
            definition_inputs
        };
        Ok(DependencyInputs {
            providers,
            providers_by_role,
            action_digests,
            available_inputs,
            early_dependencies,
        })
    }

    fn read_dependency(
        &mut self,
        dep_id: &str,
        available_inputs: Option<&mut FxHashMap<String, AvailableInput>>,
    ) -> Result<(SharedProvider, Digest)> {
        let remaining = self
            .remaining_readers
            .get_mut(dep_id)
            .with_context(|| format!("missing reader count for `{dep_id}`"))?;
        *remaining = remaining
            .checked_sub(1)
            .with_context(|| format!("dependency `{dep_id}` had no remaining readers"))?;

        let (provider, action_digest, inputs) = if let Some(event) = self.early.get(dep_id) {
            (
                &event.provider,
                Digest::of_bytes(dep_id.as_bytes()),
                &event.available_inputs,
            )
        } else if *remaining == 0 {
            let outcome = self
                .outcomes
                .remove(dep_id)
                .with_context(|| format!("missing build outcome for dependency `{dep_id}`"))?;
            if let Some(available_inputs) = available_inputs {
                available_inputs.reserve(
                    outcome
                        .available_inputs
                        .len()
                        .saturating_sub(available_inputs.len()),
                );
                for (path, mut input) in outcome.available_inputs {
                    input.same_target = false;
                    available_inputs.insert(path, input);
                }
            }
            return Ok((outcome.provider, outcome.action_digest));
        } else {
            let outcome = self
                .outcomes
                .get(dep_id)
                .with_context(|| format!("missing build outcome for dependency `{dep_id}`"))?;
            (
                &outcome.provider,
                outcome.action_digest,
                &outcome.available_inputs,
            )
        };
        let Some(available_inputs) = available_inputs else {
            return Ok((provider.clone(), action_digest));
        };
        available_inputs.reserve(inputs.len().saturating_sub(available_inputs.len()));
        for (path, input) in inputs {
            let input = AvailableInput {
                same_target: false,
                ..*input
            };
            if let Some(previous) = available_inputs.get_mut(path) {
                *previous = input;
            } else {
                available_inputs.insert(path.clone(), input);
            }
        }
        Ok((provider.clone(), action_digest))
    }
}
