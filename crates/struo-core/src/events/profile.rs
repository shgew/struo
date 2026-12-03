//! Local timing events. Unlike reporting events, these use a monotonic clock
//! and must not go through a broadcast ring that can drop causal records.

use std::future::{poll_fn, Future};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Instant;

use super::RunEventBus;

pub trait ProfileSink: Send + Sync {
    fn record(&self, event: ProfileEvent<'_>);
}

#[derive(Clone, Copy)]
pub enum ProfileEvent<'a> {
    Phase {
        phase: ProfilePhase,
        start: Instant,
        end: Instant,
    },
    Action {
        id: &'a ProfileActionId,
        identifier: Option<&'a str>,
        kind: &'a str,
        attempt: u32,
        cache: ProfileCache,
        activities: &'a [TimedActivity],
        dependencies: &'a [ProfileDependency],
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilePhase {
    Startup,
    GraphDiscovery,
    GraphLoading,
    Analysis,
    ReceiptValidation,
    Finalize,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProfileActionId {
    pub target: Arc<str>,
    pub capability: Arc<str>,
    pub index: usize,
}

impl ProfileActionId {
    #[must_use]
    pub fn new(target: &str, capability: &str, index: usize) -> Self {
        Self {
            target: Arc::from(target),
            capability: Arc::from(capability),
            index,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileCache {
    Hit,
    Miss,
    Bypass,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileActivity {
    Ready,
    Admission,
    ResourceQueue,
    OutputLockWait,
    Execution,
    ProviderExecution,
    CacheRestore,
    OutputCapture,
    Completed,
    InputWait,
}

pub struct TimedActivity {
    pub activity: ProfileActivity,
    pub start: Instant,
    pub end: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileDependencyKind {
    Input,
    Batch,
    Target,
}

pub struct ProfileDependency {
    pub producer: ProfileActionId,
    pub available_at: Instant,
    pub observed_at: Instant,
    pub kind: ProfileDependencyKind,
}

#[must_use]
pub struct PhaseSpan<'a> {
    sink: &'a dyn ProfileSink,
    phase: ProfilePhase,
    start: Instant,
}

impl<'a> PhaseSpan<'a> {
    pub fn starting_at(sink: &'a dyn ProfileSink, phase: ProfilePhase, start: Instant) -> Self {
        Self { sink, phase, start }
    }

    pub fn new(sink: &'a dyn ProfileSink, phase: ProfilePhase) -> Self {
        Self::starting_at(sink, phase, Instant::now())
    }
}

impl Drop for PhaseSpan<'_> {
    fn drop(&mut self) {
        self.sink.record(ProfileEvent::Phase {
            phase: self.phase,
            start: self.start,
            end: Instant::now(),
        });
    }
}

struct ActionIdentity {
    id: ProfileActionId,
    identifier: Option<String>,
    kind: &'static str,
}

#[derive(Default)]
struct ActionTiming {
    cache: ProfileCache,
    finished: bool,
    activities: Vec<TimedActivity>,
    dependencies: Vec<ProfileDependency>,
}

#[derive(Clone)]
pub struct ActionProfile(Arc<ActionAttempt>);

struct ActionAttempt {
    sink: Arc<dyn ProfileSink>,
    identity: Arc<ActionIdentity>,
    attempt: u32,
    timing: Mutex<ActionTiming>,
}

impl ActionProfile {
    #[must_use]
    pub fn new(
        bus: Option<&RunEventBus>,
        id: impl FnOnce() -> ProfileActionId,
        identifier: Option<&str>,
        kind: &'static str,
    ) -> Option<Self> {
        let sink = Arc::clone(bus?.profile.as_ref()?);
        Some(Self(Arc::new(ActionAttempt {
            sink,
            identity: Arc::new(ActionIdentity {
                id: id(),
                identifier: identifier.map(str::to_owned),
                kind,
            }),
            attempt: 1,
            timing: Mutex::default(),
        })))
    }

    #[must_use]
    pub fn id(&self) -> &ProfileActionId {
        &self.0.identity.id
    }

    #[must_use]
    pub fn attempt(&self, attempt: u32) -> Self {
        Self(Arc::new(ActionAttempt {
            sink: Arc::clone(&self.0.sink),
            identity: Arc::clone(&self.0.identity),
            attempt,
            timing: Mutex::default(),
        }))
    }

    pub fn instant(&self, activity: ProfileActivity) {
        self.record_activity(activity, Instant::now(), None);
    }

    pub fn span(&self, activity: ProfileActivity) -> ActionSpan<'_> {
        ActionSpan {
            action: self,
            activity,
            start: Instant::now(),
        }
    }

    pub fn record_span(&self, activity: ProfileActivity, start: Instant, end: Instant) {
        self.record_activity(activity, start, Some(end));
    }

    pub fn dependency(&self, producer: &ProfileActionId, available_at: Instant) {
        self.dependency_with_kind(producer, available_at, ProfileDependencyKind::Input);
    }

    pub fn dependency_with_kind(
        &self,
        producer: &ProfileActionId,
        available_at: Instant,
        kind: ProfileDependencyKind,
    ) {
        let edge = ProfileDependency {
            producer: producer.clone(),
            available_at,
            observed_at: Instant::now(),
            kind,
        };
        let mut timing = self.0.timing.lock().unwrap();
        if timing.finished {
            let cache = timing.cache;
            drop(timing);
            self.0.emit(cache, &[], &[edge]);
        } else {
            timing.dependencies.push(edge);
        }
    }

    pub fn set_cache(&self, cache: ProfileCache) {
        self.0.timing.lock().unwrap().cache = cache;
    }

    pub fn finish(&self, cache: ProfileCache) {
        let completed = TimedActivity {
            activity: ProfileActivity::Completed,
            start: Instant::now(),
            end: None,
        };
        let mut timing = self.0.timing.lock().unwrap();
        if cache != ProfileCache::Unknown {
            timing.cache = cache;
        }
        timing.finished = true;
        timing.activities.push(completed);
        let (cache, activities, dependencies) = (
            timing.cache,
            std::mem::take(&mut timing.activities),
            std::mem::take(&mut timing.dependencies),
        );
        drop(timing);
        self.0.emit(cache, &activities, &dependencies);
    }

    fn record_activity(&self, activity: ProfileActivity, start: Instant, end: Option<Instant>) {
        let activity = TimedActivity {
            activity,
            start,
            end,
        };
        let mut timing = self.0.timing.lock().unwrap();
        if timing.finished {
            let cache = timing.cache;
            drop(timing);
            self.0.emit(cache, &[activity], &[]);
        } else {
            timing.activities.push(activity);
        }
    }
}

impl std::fmt::Debug for ActionProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActionProfile")
            .field("id", self.id())
            .field("attempt", &self.0.attempt)
            .finish_non_exhaustive()
    }
}

impl ActionAttempt {
    fn emit(
        &self,
        cache: ProfileCache,
        activities: &[TimedActivity],
        dependencies: &[ProfileDependency],
    ) {
        self.sink.record(ProfileEvent::Action {
            id: &self.identity.id,
            identifier: self.identity.identifier.as_deref(),
            kind: self.identity.kind,
            attempt: self.attempt,
            cache,
            activities,
            dependencies,
        });
    }
}

impl Drop for ActionAttempt {
    fn drop(&mut self) {
        let timing = self.timing.get_mut().unwrap();
        if timing.finished {
            return;
        }
        let timing = std::mem::take(timing);
        self.emit(timing.cache, &timing.activities, &timing.dependencies);
    }
}

#[must_use]
pub struct ActionSpan<'a> {
    action: &'a ActionProfile,
    activity: ProfileActivity,
    start: Instant,
}

impl Drop for ActionSpan<'_> {
    fn drop(&mut self) {
        self.action
            .record_span(self.activity, self.start, Instant::now());
    }
}

/// Record the time a resource acquisition is pending, excluding immediate grants.
pub async fn observe_resource_queue<T>(
    acquire: impl Future<Output = T>,
    profile: Option<&ActionProfile>,
) -> T {
    let Some(profile) = profile else {
        return acquire.await;
    };
    let mut acquire = std::pin::pin!(acquire);
    let mut waiting = None;
    poll_fn(|cx| match acquire.as_mut().poll(cx) {
        Poll::Pending => {
            waiting.get_or_insert_with(|| profile.span(ProfileActivity::ResourceQueue));
            Poll::Pending
        }
        Poll::Ready(permit) => {
            drop(waiting.take());
            Poll::Ready(permit)
        }
    })
    .await
}
