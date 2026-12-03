use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result};
use struo_cas::Digest;
use struo_core::events::profile::{ActionProfile, ProfileActionId, ProfileActivity};
use struo_frontend::analysis::{DeclaredAction, DeclaredActionOperation, SharedProvider};
use tokio::sync::{mpsc, watch};

use super::scheduler::{ProfileRelease, ScheduleProfile};
use super::{AvailableInput, BuildOutcome};

mod output_index;
use output_index::OutputIndex;

pub(super) struct EarlyTarget {
    pub target_id: String,
    pub provider: SharedProvider,
    pub available_inputs: BTreeMap<String, AvailableInput>,
}

type OutputSender = watch::Sender<Option<AvailableInput>>;
type OutputReceiver = watch::Receiver<Option<AvailableInput>>;
type OutputPublications = Arc<Mutex<BTreeMap<Arc<str>, OutputPublication>>>;

#[derive(Clone)]
struct OutputPublication {
    producer: Option<Arc<ProfileActionId>>,
    available_at: Instant,
}

#[derive(Default)]
struct OutputProfile {
    producers: BTreeMap<Arc<str>, Arc<ProfileActionId>>,
    publications: OutputPublications,
}

#[derive(Default)]
struct InputProfiles<'a> {
    inputs: HashMap<&'a str, Vec<&'a ActionProfile>>,
    outputs: BTreeMap<Arc<str>, ProfiledInput<'a>>,
}

struct ProfiledInput<'a> {
    publications: OutputPublications,
    requested_at: Option<Instant>,
    consumers: Vec<&'a ActionProfile>,
}

impl ProfiledInput<'_> {
    async fn receive(&self, path: &str, state: &mut OutputReceiver) -> Result<AvailableInput> {
        // The batch can poll this watch after its output has already arrived.
        loop {
            let ready = {
                let publications = self.publications.lock().unwrap();
                (*state.borrow_and_update()).map(|input| (input, publications.get(path).cloned()))
            };
            if let Some((input, publication)) = ready {
                if let Some(publication) = publication {
                    for consumer in &self.consumers {
                        if let Some(requested_at) = self.requested_at {
                            consumer.record_span(
                                ProfileActivity::InputWait,
                                requested_at,
                                publication.available_at,
                            );
                        }
                        if let Some(producer) = &publication.producer {
                            consumer.dependency(producer, publication.available_at);
                        }
                    }
                }
                return Ok(input);
            }
            state
                .changed()
                .await
                .context("output producer disappeared")?;
        }
    }
}

async fn receive_input(state: &mut OutputReceiver) -> Result<AvailableInput> {
    loop {
        if let Some(input) = *state.borrow_and_update() {
            return Ok(input);
        }
        state
            .changed()
            .await
            .context("output producer disappeared")?;
    }
}

fn publish_output(
    path: &Arc<str>,
    output: &OutputSender,
    input: AvailableInput,
    profile: Option<&OutputProfile>,
    producer: impl FnOnce(&OutputProfile) -> Option<Arc<ProfileActionId>>,
    first_announcement: bool,
) -> Option<ProfileRelease> {
    let Some(profile) = profile else {
        output.send_replace(Some(input));
        return None;
    };
    // Sample the watch value and when it became available as a pair.
    let mut publications = profile.publications.lock().unwrap();
    if output
        .borrow()
        .as_ref()
        .is_none_or(|old| old.blob_digest != input.blob_digest)
    {
        publications.insert(
            Arc::clone(path),
            OutputPublication {
                producer: producer(profile),
                available_at: Instant::now(),
            },
        );
    }
    output.send_replace(Some(input));
    if !first_announcement {
        return None;
    }
    let publication = publications.get(path)?;
    Some(ProfileRelease {
        producer: Arc::clone(publication.producer.as_ref()?),
        available_at: publication.available_at,
    })
}

struct Target {
    provider: SharedProvider,
    available_inputs: BTreeMap<String, AvailableInput>,
    outputs: BTreeMap<Arc<str>, OutputSender>,
    profile: Option<Box<OutputProfile>>,
    completed_outputs: HashSet<String>,
    announced: bool,
}

struct OutputLocation {
    owner: Arc<str>,
    path: Arc<str>,
}

#[derive(Default)]
struct Registry {
    targets: HashMap<Arc<str>, Target>,
    outputs: OutputIndex<OutputLocation>,
}

impl Registry {
    fn has_foreign_outputs(&self, owner: &str) -> bool {
        !self.outputs.is_empty() && (self.targets.len() > 1 || !self.targets.contains_key(owner))
    }

    fn insert_target(&mut self, id: &str, target: Target) {
        if let Some(previous) = self.targets.get(id) {
            for path in previous.outputs.keys() {
                self.outputs.remove(Path::new(path.as_ref()), |output| {
                    output.owner.as_ref() == id
                });
            }
        }
        let owner = Arc::<str>::from(id);
        for path in target.outputs.keys() {
            self.outputs.insert(
                Path::new(path.as_ref()),
                OutputLocation {
                    owner: Arc::clone(&owner),
                    path: Arc::clone(path),
                },
            );
        }
        self.targets.insert(owner, target);
    }

    fn subscribe<'a>(
        &self,
        owner: &str,
        paths: HashSet<&'a str>,
        mut profiles: Option<&mut InputProfiles<'a>>,
    ) -> BTreeMap<Arc<str>, OutputReceiver> {
        let mut waiting = BTreeMap::new();
        for path in paths {
            for output in self.outputs.overlapping(Path::new(path)) {
                if output.owner.as_ref() != owner {
                    waiting.entry(Arc::clone(&output.path)).or_insert_with(|| {
                        let target = &self.targets[&output.owner];
                        let state = target.outputs[&output.path].subscribe();
                        if let (Some(profiles), Some(profile)) = (&mut profiles, &target.profile) {
                            profiles.outputs.insert(
                                Arc::clone(&output.path),
                                ProfiledInput {
                                    publications: Arc::clone(&profile.publications),
                                    requested_at: state.borrow().is_none().then(Instant::now),
                                    consumers: Vec::new(),
                                },
                            );
                        }
                        state
                    });
                    if let Some(profiles) = &mut profiles {
                        let target = &self.targets[&output.owner];
                        if let (Some(input), Some(profile), Some(consumers)) = (
                            profiles.outputs.get_mut(&output.path),
                            &target.profile,
                            profiles.inputs.get(path),
                        ) {
                            if Arc::ptr_eq(&input.publications, &profile.publications) {
                                for &consumer in consumers {
                                    if !input
                                        .consumers
                                        .iter()
                                        .any(|other| other.id() == consumer.id())
                                    {
                                        input.consumers.push(consumer);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        waiting
    }
}

pub(super) struct Pipeline {
    registry: Mutex<Registry>,
    events: mpsc::Sender<EarlyTarget>,
    completed_producers: HashSet<String>,
    profile: Option<Arc<ScheduleProfile>>,
}

impl Pipeline {
    pub fn new(
        capacity: usize,
        completed_producers: HashSet<String>,
        profile: Option<Arc<ScheduleProfile>>,
    ) -> (Self, mpsc::Receiver<EarlyTarget>) {
        let (events, receiver) = mpsc::channel(capacity.max(1));
        (
            Self {
                registry: Mutex::default(),
                events,
                completed_producers,
                profile,
            },
            receiver,
        )
    }

    pub fn register(
        &self,
        id: &str,
        provider: SharedProvider,
        actions: &[DeclaredAction],
        available_inputs: &BTreeMap<String, AvailableInput>,
        workspace_local: bool,
    ) -> Result<()> {
        let completion_paths = provider
            .get("action_completion_outputs")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .collect::<HashSet<_>>();
        if !workspace_local
            && completion_paths.is_empty()
            && !actions
                .iter()
                .any(|action| !action.ready_outputs.is_empty())
        {
            return Ok(());
        }
        if provider
            .get("materialize_before_dependent_analysis")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            anyhow::ensure!(
                !actions
                    .iter()
                    .any(|action| !action.ready_outputs.is_empty()),
                "ready outputs cannot be published before required target materialization"
            );
            return Ok(());
        }
        let deferred = actions.iter().any(|action| {
            matches!(
                action.operation,
                Some(struo_frontend::analysis::DeclaredActionOperation::ExpandActions { .. })
            )
        });
        if deferred && (workspace_local || !completion_paths.is_empty()) {
            return Ok(());
        }
        anyhow::ensure!(
            !deferred,
            "ready-output producers cannot contain deferred action expansion"
        );
        for (index, action) in actions.iter().enumerate().filter(|_| !workspace_local) {
            for ready in &action.ready_outputs {
                anyhow::ensure!(
                    !action.intermediate && action.operation.is_none(),
                    "ready outputs require a non-intermediate command action"
                );
                for (other_index, other) in actions.iter().enumerate() {
                    for path in action_writes(other) {
                        if other_index == index
                            && (path == &ready.path || other.clean_paths.contains(path))
                        {
                            continue;
                        }
                        let path = std::path::Path::new(path);
                        let ready_path = std::path::Path::new(&ready.path);
                        anyhow::ensure!(
                            !path.starts_with(ready_path) && !ready_path.starts_with(path),
                            "ready output `{}` overlaps another action write",
                            ready.path
                        );
                    }
                }
            }
        }
        let completed_outputs = if self.completed_producers.contains(id) {
            completion_outputs(actions, workspace_local, &completion_paths)
        } else {
            HashSet::new()
        };
        let outputs = actions
            .iter()
            .flat_map(|action| &action.outputs)
            .map(|path| (Arc::<str>::from(path.as_str()), watch::channel(None).0))
            .collect();
        self.registry.lock().unwrap().insert_target(
            id,
            Target {
                provider,
                available_inputs: available_inputs.clone(),
                outputs,
                profile: self.profile.as_ref().map(|_| Box::default()),
                completed_outputs,
                announced: false,
            },
        );
        Ok(())
    }

    pub fn can_publish_completed(&self, id: &str, path: &str) -> bool {
        self.registry
            .lock()
            .unwrap()
            .targets
            .get(id)
            .is_some_and(|target| target.completed_outputs.contains(path))
    }

    pub async fn ready(
        &self,
        id: &str,
        path: &str,
        digest: Digest,
        profile: Option<&ActionProfile>,
    ) -> Result<()> {
        self.publish(
            id,
            path,
            AvailableInput {
                blob_digest: digest,
                same_target: false,
                materialized: true,
            },
            profile,
        )
        .await
    }

    pub async fn action_complete(
        &self,
        id: &str,
        outputs: &BTreeMap<String, Digest>,
        materialized: bool,
        profile: Option<&ActionProfile>,
    ) -> Result<()> {
        if let Some(profile) = profile {
            let mut registry = self.registry.lock().unwrap();
            if let Some(target) = registry.targets.get_mut(id) {
                if let Some(output_profile) = &mut target.profile {
                    let mut producer = None;
                    output_profile
                        .producers
                        .extend(outputs.keys().filter_map(|path| {
                            let (path, _) = target.outputs.get_key_value(path.as_str())?;
                            let producer =
                                producer.get_or_insert_with(|| Arc::new(profile.id().clone()));
                            Some((Arc::clone(path), Arc::clone(producer)))
                        }));
                }
            }
        }
        for (path, digest) in outputs {
            if self.can_publish_completed(id, path) {
                self.publish(
                    id,
                    path,
                    AvailableInput {
                        blob_digest: *digest,
                        same_target: false,
                        materialized,
                    },
                    profile,
                )
                .await?;
            }
        }
        Ok(())
    }

    async fn publish(
        &self,
        id: &str,
        path: &str,
        input: AvailableInput,
        action: Option<&ActionProfile>,
    ) -> Result<()> {
        let event = {
            let mut registry = self.registry.lock().unwrap();
            let target = registry
                .targets
                .get_mut(id)
                .context("missing early-output producer")?;
            let (path, output) = target
                .outputs
                .get_key_value(path)
                .context("unknown early output")?;
            let first_release = publish_output(
                path,
                output,
                input,
                target.profile.as_deref(),
                |_| action.map(|action| Arc::new(action.id().clone())),
                !target.announced,
            );
            if target.announced {
                None
            } else {
                target.announced = true;
                if let (Some(release), Some(profile)) = (first_release, &self.profile) {
                    profile.publish_early(id, release);
                }
                let mut available_inputs = std::mem::take(&mut target.available_inputs);
                available_inputs.insert(path.to_string(), input);
                Some(EarlyTarget {
                    target_id: id.to_string(),
                    provider: target.provider.clone(),
                    available_inputs,
                })
            }
        };
        if let Some(event) = event {
            self.events
                .send(event)
                .await
                .context("graph scheduler stopped")?;
        }
        Ok(())
    }

    pub async fn inputs<'a>(
        &self,
        owner: &str,
        paths: impl Iterator<Item = (&'a str, Option<&'a ActionProfile>)>,
    ) -> Result<BTreeMap<String, AvailableInput>> {
        if !self.registry.lock().unwrap().has_foreign_outputs(owner) {
            return Ok(BTreeMap::new());
        }
        let mut unique_paths = HashSet::new();
        let mut profiles = None;
        for (path, consumer) in paths {
            unique_paths.insert(path);
            if let Some(consumer) = consumer {
                profiles
                    .get_or_insert_with(InputProfiles::default)
                    .inputs
                    .entry(path)
                    .or_default()
                    .push(consumer);
            }
        }
        let waiting =
            self.registry
                .lock()
                .unwrap()
                .subscribe(owner, unique_paths, profiles.as_mut());
        let mut inputs = BTreeMap::new();
        for (path, mut state) in waiting {
            let profile = profiles
                .as_ref()
                .and_then(|profiles| profiles.outputs.get(&path))
                .filter(|input| !input.consumers.is_empty());
            let input = match profile {
                Some(profile) => profile.receive(&path, &mut state).await?,
                None => receive_input(&mut state).await?,
            };
            inputs.insert(path.to_string(), input);
        }
        Ok(inputs)
    }

    pub fn validate(&self, id: &str, outputs: &BTreeMap<String, Digest>) -> Result<()> {
        let registry = self.registry.lock().unwrap();
        if let Some(target) = registry.targets.get(id) {
            for (path, state) in &target.outputs {
                if let Some(early) = *state.borrow() {
                    if let Some(digest) = outputs.get(path.as_ref()) {
                        anyhow::ensure!(
                            early.blob_digest == *digest,
                            "early output `{path}` changed after readiness"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    pub fn complete(&self, id: &str, outcome: &BuildOutcome, restored: bool) -> Result<()> {
        self.validate(id, &outcome.result.outputs)?;
        let mut registry = self.registry.lock().unwrap();
        if let Some(target) = registry.targets.get_mut(id) {
            target.available_inputs.clear();
            for (path, state) in &target.outputs {
                anyhow::ensure!(
                    state.borrow().is_none() || outcome.result.outputs.contains_key(path.as_ref()),
                    "ready output `{path}` missing at target completion"
                );
                if let Some(input) = outcome.available_inputs.get(path.as_ref()) {
                    let same_target = input.same_target;
                    let mut input = *input;
                    input.same_target = false;
                    if restored && outcome.outputs.iter().any(|output| output == path.as_ref()) {
                        input.materialized = true;
                    }
                    let _ = publish_output(
                        path,
                        state,
                        input,
                        target.profile.as_deref(),
                        |profile| {
                            if same_target {
                                profile.producers.get(path).cloned()
                            } else {
                                None
                            }
                        },
                        false,
                    );
                }
            }
        }
        Ok(())
    }
}

fn action_writes(action: &DeclaredAction) -> impl Iterator<Item = &String> {
    action
        .outputs
        .iter()
        .chain(&action.clean_paths)
        .chain(action.stdout.iter())
        .chain(action.stderr.iter())
        .chain(action.arg_files.iter().map(|file| &file.path))
}

fn completion_outputs(
    actions: &[DeclaredAction],
    workspace_local: bool,
    completion_paths: &HashSet<&str>,
) -> HashSet<String> {
    actions
        .iter()
        .enumerate()
        .filter(|(_, action)| {
            !action.intermediate
                && matches!(
                    action.operation,
                    None | Some(DeclaredActionOperation::WriteFile { .. })
                )
        })
        .flat_map(|(index, action)| {
            action.outputs.iter().filter(move |output| {
                let selected = completion_paths.contains(output.as_str())
                    || (workspace_local && action.operation.is_none());
                if !selected {
                    return false;
                }
                let output = std::path::Path::new(output);
                !actions.iter().enumerate().any(|(other_index, other)| {
                    other_index != index
                        && action_writes(other).any(|path| {
                            let path = std::path::Path::new(path);
                            path.starts_with(output) || output.starts_with(path)
                        })
                })
            })
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use struo_core::events::profile::{ProfileDependencyKind, ProfileEvent, ProfileSink};
    use struo_core::RunEventBus;

    use super::*;

    fn target(paths: &[&str], profile: bool) -> Target {
        Target {
            provider: serde_json::Value::Null.into(),
            available_inputs: BTreeMap::new(),
            outputs: paths
                .iter()
                .map(|&path| (Arc::from(path), watch::channel(None).0))
                .collect(),
            profile: profile.then(Box::default),
            completed_outputs: HashSet::new(),
            announced: false,
        }
    }

    #[test]
    fn subscriptions_exclude_the_owner_and_follow_replaced_targets() {
        let mut registry = Registry::default();
        registry.insert_target("consumer", target(&["out/owned", "out/shared"], false));
        registry.insert_target("producer", target(&["out/old", "out/shared"], false));

        let paths = HashSet::from(["out", "out/./shared"]);
        let waiting = registry.subscribe("consumer", paths.clone(), None);
        assert_eq!(
            waiting.keys().map(AsRef::as_ref).collect::<Vec<&str>>(),
            ["out/old", "out/shared"],
        );

        registry.insert_target("producer", target(&["out/new"], false));
        assert!(waiting["out/shared"].has_changed().is_err());
        let waiting = registry.subscribe("consumer", paths, None);
        assert_eq!(
            waiting.keys().map(AsRef::as_ref).collect::<Vec<&str>>(),
            ["out/new"],
        );
    }

    #[derive(Default)]
    struct Sink(Mutex<BTreeMap<usize, Observation>>);

    struct Observation {
        releases: Vec<(ProfileActionId, Instant)>,
        waits: Vec<(Instant, Instant)>,
    }

    impl ProfileSink for Sink {
        fn record(&self, event: ProfileEvent<'_>) {
            if let ProfileEvent::Action {
                id,
                activities,
                dependencies,
                ..
            } = event
            {
                assert!(dependencies
                    .iter()
                    .all(|edge| edge.kind == ProfileDependencyKind::Input));
                let observation = Observation {
                    releases: dependencies
                        .iter()
                        .map(|edge| (edge.producer.clone(), edge.available_at))
                        .collect(),
                    waits: activities
                        .iter()
                        .filter(|span| span.activity == ProfileActivity::InputWait)
                        .map(|span| (span.start, span.end.unwrap()))
                        .collect(),
                };
                self.0.lock().unwrap().insert(id.index, observation);
            }
        }
    }

    #[tokio::test]
    async fn profile_attributes_pending_inputs_from_subscription_to_publication() {
        let sink = Arc::new(Sink::default());
        let bus = RunEventBus::new(4).with_profile(sink.clone());
        let action = |target, index| {
            ActionProfile::new(
                Some(&bus),
                || ProfileActionId::new(target, "build", index),
                None,
                "command",
            )
            .unwrap()
        };
        let (pipeline, _events) = Pipeline::new(1, HashSet::new(), Some(Arc::default()));
        let paths = ["out/already", "out/pending", "out/other", "out/z"];
        pipeline
            .registry
            .lock()
            .unwrap()
            .insert_target("producer", target(&paths, true));
        let already = action("producer", 0);
        let pending = action("producer", 1);
        let unrelated = action("producer", 2);
        let consumer = action("consumer", 3);
        let sibling = action("consumer", 4);
        let later = action("producer", 5);
        let other_consumer = action("consumer", 6);
        let digest = Digest::of_bytes(b"output");
        pipeline
            .ready("producer", "out/already", digest, Some(&already))
            .await
            .unwrap();
        let requested_after = Instant::now();
        let (subscribed_by, published_by) = {
            let waiting = pipeline.inputs(
                "consumer",
                [
                    ("out/already", Some(&consumer)),
                    ("out/pending", Some(&consumer)),
                    ("out/already", Some(&sibling)),
                    ("out/z", Some(&other_consumer)),
                ]
                .into_iter(),
            );
            tokio::pin!(waiting);
            assert!(futures::poll!(&mut waiting).is_pending());
            let subscribed_by = Instant::now();
            pipeline
                .ready("producer", "out/z", digest, Some(&later))
                .await
                .unwrap();
            pipeline
                .ready("producer", "out/other", digest, Some(&unrelated))
                .await
                .unwrap();
            assert!(futures::poll!(&mut waiting).is_pending());
            pipeline
                .ready("producer", "out/pending", digest, Some(&pending))
                .await
                .unwrap();
            let published_by = Instant::now();
            // A repeat publication, such as final capture, must not move the release.
            pipeline
                .ready("producer", "out/pending", digest, Some(&pending))
                .await
                .unwrap();
            waiting.await.unwrap();
            (subscribed_by, published_by)
        };
        drop(consumer);
        drop(sibling);
        drop(other_consumer);

        let seen = std::mem::take(&mut *sink.0.lock().unwrap());
        assert_eq!(seen[&3].releases.len(), 2);
        assert_eq!(seen[&6].releases.len(), 1);
        for (index, expected) in [(3, pending.id()), (6, later.id())] {
            let (_, available_at) = seen[&index]
                .releases
                .iter()
                .find(|(producer, _)| producer == expected)
                .expect("expected the pending input release");
            let [(start, end)] = seen[&index].waits.as_slice() else {
                panic!("expected exactly one input wait");
            };
            assert!((requested_after..=subscribed_by).contains(start));
            assert_eq!(end, available_at);
            assert!(*end <= published_by);
        }
        assert!(seen[&6].waits[0].1 <= seen[&3].waits[0].1);
        let [(producer, available_at)] = seen[&4].releases.as_slice() else {
            panic!("expected exactly one already-published input release");
        };
        assert_eq!(producer, already.id());
        assert!(*available_at <= requested_after);
        assert!(seen[&3]
            .releases
            .contains(&(producer.clone(), *available_at)));
        assert!(seen[&4].waits.is_empty());
    }
}
