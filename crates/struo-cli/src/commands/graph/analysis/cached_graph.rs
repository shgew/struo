use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use struo_frontend::deferred_graph::DeferredExpansion;
use struo_frontend::GraphTarget;

pub(super) const MAX_BYTES: u64 = 16 * 1024 * 1024;
pub(super) const MEMORY_BYTES: u64 = MAX_BYTES * 16;

#[derive(Deserialize, Serialize)]
pub(super) struct CachedGraph {
    targets: Vec<CachedTarget>,
    expansions: Vec<Arc<DeferredExpansion>>,
    definitions: Vec<Vec<String>>,
}

#[derive(Deserialize, Serialize)]
struct CachedTarget {
    target: GraphTarget,
    expansion: Option<usize>,
    definition: Option<usize>,
}

impl CachedGraph {
    pub(super) fn encode<'a>(targets: impl IntoIterator<Item = &'a GraphTarget>) -> Self {
        let mut result = Self {
            targets: Vec::new(),
            expansions: Vec::new(),
            definitions: Vec::new(),
        };
        let mut pointers = HashMap::new();
        let mut definitions = HashMap::new();
        for target in targets {
            let expansion = target.deferred.as_ref().map(|value| {
                *pointers.entry(Arc::as_ptr(value)).or_insert_with(|| {
                    if let Some(index) = result.expansions.iter().position(|entry| entry == value) {
                        index
                    } else {
                        result.expansions.push(value.clone());
                        result.expansions.len() - 1
                    }
                })
            });
            let definition = (!target.definition_deps.is_empty()).then(|| {
                *definitions
                    .entry(target.definition_deps.as_slice())
                    .or_insert_with(|| {
                        result.definitions.push(target.definition_deps.clone());
                        result.definitions.len() - 1
                    })
            });
            result.targets.push(CachedTarget {
                target: GraphTarget {
                    label: target.label.clone(),
                    kind: target.kind.clone(),
                    deps: target.deps.clone(),
                    dependency_edges: target.dependency_edges.clone(),
                    definition_deps: Vec::new(),
                    srcs: target.srcs.clone(),
                    visibility: target.visibility.clone(),
                    attrs: target.attrs.clone(),
                    capabilities: target.capabilities.clone(),
                    providers: target.providers.clone(),
                    tools: target.tools.clone(),
                    diagnostics: target.diagnostics.clone(),
                    deferred: None,
                },
                expansion,
                definition,
            });
        }
        result
    }

    pub(super) fn decode(self) -> Option<Vec<GraphTarget>> {
        let sizes = self
            .definitions
            .iter()
            .map(|values| {
                values.iter().fold(0_u64, |bytes, value| {
                    bytes.saturating_add((size_of::<String>() + value.len()) as u64)
                })
            })
            .collect::<Vec<_>>();
        let mut bytes = 0_u64;
        for entry in &self.targets {
            if entry.target.deferred.is_some() || !entry.target.definition_deps.is_empty() {
                return None;
            }
            if let Some(index) = entry.expansion {
                self.expansions.get(index)?;
            }
            if let Some(index) = entry.definition {
                bytes = bytes.checked_add(*sizes.get(index)?)?;
                if bytes > MEMORY_BYTES / 4 {
                    return None;
                }
            }
        }
        Some(
            self.targets
                .into_iter()
                .map(|entry| {
                    let mut target = entry.target;
                    target.deferred = entry.expansion.map(|index| self.expansions[index].clone());
                    target.definition_deps = entry
                        .definition
                        .map_or_default(|index| self.definitions[index].clone());
                    target
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests;
