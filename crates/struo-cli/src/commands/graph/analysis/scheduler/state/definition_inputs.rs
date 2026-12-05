use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use rustc_hash::FxHashMap;
use struo_core::{EvictableCache, ResourcePermit, ResourcePool};

use super::AvailableInput;

#[derive(Debug)]
pub(super) struct Entry {
    pub inputs: Vec<(String, AvailableInput)>,
    _permit: ResourcePermit,
}

#[derive(Debug)]
pub(super) struct DefinitionInputs {
    resources: Arc<ResourcePool>,
    groups: FxHashMap<String, usize>,
    entries: Mutex<FxHashMap<Vec<String>, Arc<Entry>>>,
}

impl DefinitionInputs {
    pub fn new<'a>(
        ids: impl Iterator<Item = &'a String>,
        resources: Arc<ResourcePool>,
    ) -> Arc<Self> {
        let mut ids: Vec<_> = ids.cloned().collect();
        ids.sort_unstable();
        let cache = Arc::new(Self {
            resources,
            groups: ids
                .into_iter()
                .enumerate()
                .map(|(i, id)| (id, i / 32))
                .collect(),
            entries: Mutex::new(FxHashMap::default()),
        });
        cache
            .resources
            .register_cache(&(cache.clone() as Arc<dyn EvictableCache>));
        cache
    }

    pub fn groups<'a>(&self, ids: impl Iterator<Item = &'a String>) -> Vec<Vec<String>> {
        let mut groups: Vec<Vec<String>> = Vec::new();
        let mut previous = None;
        for id in ids {
            let group = self.groups.get(id);
            if previous != group || groups.is_empty() {
                groups.push(Vec::new());
            }
            groups.last_mut().unwrap().push(id.clone());
            previous = group;
        }
        groups
    }

    pub fn get(&self, ids: &[String]) -> Option<Arc<Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(ids)
            .cloned()
    }

    pub fn store(&self, ids: Vec<String>, inputs: &BTreeMap<String, AvailableInput>) {
        let bytes = size_of::<Entry>()
            + 2 * size_of::<(Vec<String>, Arc<Entry>)>()
            + 4 * size_of::<usize>()
            + ids.capacity() * size_of::<String>()
            + ids.iter().map(String::capacity).sum::<usize>()
            + inputs.len() * size_of::<(String, AvailableInput)>()
            + inputs.keys().map(String::len).sum::<usize>();
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if entries.contains_key(&ids) {
            return;
        }
        if let Some(permit) = self.resources.try_reserve_memory(bytes as u64) {
            entries.insert(
                ids,
                Arc::new(Entry {
                    inputs: inputs
                        .iter()
                        .map(|(path, input)| (path.clone(), *input))
                        .collect(),
                    _permit: permit,
                }),
            );
        }
    }
}

impl EvictableCache for DefinitionInputs {
    fn evict(&self) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}
