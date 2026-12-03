use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use struo_core::events::profile::{ActionProfile, ProfileActionId, ProfileDependencyKind};

#[derive(Clone)]
pub(in super::super) struct ProfileRelease {
    pub producer: Arc<ProfileActionId>,
    pub available_at: Instant,
}

impl ProfileRelease {
    pub fn observe(&self, consumer: &ActionProfile, kind: ProfileDependencyKind) {
        consumer.dependency_with_kind(&self.producer, self.available_at, kind);
    }
}

#[derive(Default)]
struct TargetProfile {
    first_release: Option<ProfileRelease>,
    frontier: Vec<ProfileRelease>,
    completed_at: Option<Instant>,
}

#[derive(Default)]
struct Releases {
    targets: HashMap<String, TargetProfile>,
    definitions: HashMap<String, Arc<[ProfileRelease]>>,
}

impl Releases {
    fn target<'a>(&'a self, id: &str, early: bool) -> impl Iterator<Item = ProfileRelease> + 'a {
        let target = self.targets.get(id);
        let first = target
            .filter(|_| early)
            .and_then(|target| target.first_release.clone());
        let completed = target
            .filter(|_| !early)
            .and_then(|target| Some((target.completed_at?, target.frontier.iter())));
        first
            .into_iter()
            .chain(completed.into_iter().flat_map(|(available_at, actions)| {
                actions.map(move |release| ProfileRelease {
                    producer: Arc::clone(&release.producer),
                    available_at,
                })
            }))
    }

    fn prerequisites<'a>(
        &self,
        id: &str,
        dependencies: impl Iterator<Item = &'a String>,
        accepts_early: bool,
    ) -> Vec<ProfileRelease> {
        let definition = self
            .definitions
            .get(id)
            .into_iter()
            .flat_map(|edges| edges.iter().cloned());
        definition
            .chain(dependencies.flat_map(|dependency| self.target(dependency, accepts_early)))
            .collect()
    }
}

#[derive(Default)]
pub(in super::super) struct ScheduleProfile(Mutex<Releases>);

impl ScheduleProfile {
    pub fn start_target(&self, id: &str) {
        self.0
            .lock()
            .unwrap()
            .targets
            .insert(id.to_owned(), TargetProfile::default());
    }

    pub fn target_releases(&self, id: &str, early: bool) -> Vec<ProfileRelease> {
        self.0.lock().unwrap().target(id, early).collect()
    }

    pub fn definition_releases(&self, id: &str) -> Vec<ProfileRelease> {
        self.0
            .lock()
            .unwrap()
            .definitions
            .get(id)
            .map_or_else(Vec::new, |releases| releases.to_vec())
    }

    pub fn capability_prerequisites<'a>(
        &self,
        id: &str,
        dependencies: impl Iterator<Item = &'a String>,
    ) -> Vec<ProfileRelease> {
        self.0
            .lock()
            .unwrap()
            .prerequisites(id, dependencies, false)
    }

    pub fn record_frontier(&self, id: &str, frontier: Vec<ProfileRelease>) {
        if let Some(target) = self.0.lock().unwrap().targets.get_mut(id) {
            target.frontier = frontier;
        }
    }

    pub fn publish_early(&self, id: &str, release: ProfileRelease) {
        if let Some(target) = self.0.lock().unwrap().targets.get_mut(id) {
            target.first_release = Some(release);
        }
    }

    pub fn observe_completion(&self, id: &str) {
        if let Some(target) = self.0.lock().unwrap().targets.get_mut(id) {
            target.completed_at = Some(Instant::now());
        }
    }

    pub fn publish_definitions<'a>(
        &self,
        ids: impl Iterator<Item = &'a String>,
        inputs: &[ProfileRelease],
    ) {
        let mut state = self.0.lock().unwrap();
        if inputs.is_empty() {
            for id in ids {
                state.definitions.remove(id);
            }
            return;
        }
        let published_at = Instant::now();
        let mut producers = HashSet::new();
        let releases = inputs
            .iter()
            .filter(|&release| producers.insert(release.producer.as_ref()))
            .map(|release| ProfileRelease {
                producer: Arc::clone(&release.producer),
                available_at: published_at,
            })
            .collect::<Arc<[_]>>();
        for id in ids {
            state.definitions.insert(id.clone(), Arc::clone(&releases));
        }
    }
}
