use std::io::{BufWriter, Write};
use std::time::Instant;

use serde::Serialize;
use struo_core::events::profile::{
    ProfileActionId, ProfileActivity, ProfileCache, ProfileDependencyKind, ProfileEvent,
    ProfilePhase,
};
use tempfile::NamedTempFile;

pub(super) struct TraceWriter {
    out: BufWriter<NamedTempFile>,
    start: Instant,
    pid: u32,
    lanes: Vec<u64>,
    first: bool,
    error: Option<anyhow::Error>,
}

impl TraceWriter {
    pub(super) fn new(mut out: BufWriter<NamedTempFile>, start: Instant) -> anyhow::Result<Self> {
        out.write_all(br#"{"traceEvents":["#)?;
        Ok(Self {
            out,
            start,
            pid: std::process::id(),
            lanes: Vec::new(),
            first: true,
            error: None,
        })
    }

    pub(super) fn record(&mut self, scope: u64, event: ProfileEvent<'_>) {
        match event {
            ProfileEvent::Phase { phase, start, end } => {
                let ts = self.micros(start);
                let end = self.micros(end);
                let tid = self.lane(ts, end);
                self.write(
                    "phase",
                    phase_name(phase),
                    tid,
                    ts,
                    Some(end - ts),
                    EmptyArgs {},
                );
            }
            ProfileEvent::Action {
                id,
                identifier,
                kind,
                attempt,
                cache,
                activities,
                dependencies,
            } => {
                let times = activities.iter().flat_map(|activity| {
                    [Some(activity.start), activity.end].into_iter().flatten()
                });
                let times = times.chain(dependencies.iter().map(|edge| edge.observed_at));
                let Some((first, last)) = times.fold(None, |window, at| {
                    Some(
                        window.map_or((at, at), |(first, last): (Instant, Instant)| {
                            (first.min(at), last.max(at))
                        }),
                    )
                }) else {
                    return;
                };
                let tid = self.lane(self.micros(first), self.micros(last));
                let action_id = action_id(scope, id);
                let args = ActionArgs {
                    action_id: &action_id,
                    target: &id.target,
                    capability: &id.capability,
                    action_index: id.index,
                    identifier,
                    kind,
                    cache: cache_name(cache),
                    attempt,
                };
                for activity in activities {
                    let ts = self.micros(activity.start);
                    self.write(
                        "action",
                        activity_name(activity.activity),
                        tid,
                        ts,
                        activity.end.map(|end| self.micros(end) - ts),
                        &args,
                    );
                }
                for edge in dependencies {
                    let producer = self::action_id(scope, &edge.producer);
                    self.write(
                        "dependency",
                        "dependency",
                        tid,
                        self.micros(edge.observed_at),
                        None,
                        DependencyArgs {
                            consumer: &args,
                            producer_action_ids: [&producer],
                            producer_available_at_us: self.micros(edge.available_at),
                            edge_kind: dependency_kind(edge.kind),
                        },
                    );
                }
            }
        }
    }

    pub(super) fn finish(
        mut self,
        end: Instant,
        success: bool,
    ) -> anyhow::Result<BufWriter<NamedTempFile>> {
        self.write(
            "invocation",
            "build",
            0,
            0,
            Some(self.micros(end)),
            InvocationArgs { success },
        );
        if let Some(error) = self.error {
            return Err(error);
        }
        self.out.write_all(b"]}\n")?;
        Ok(self.out)
    }

    fn micros(&self, at: Instant) -> u64 {
        u64::try_from(at.saturating_duration_since(self.start).as_micros()).unwrap_or(u64::MAX)
    }

    // Keep concurrently running activities on different visual tracks, while
    // streaming completed records without retaining the entire invocation.
    fn lane(&mut self, start: u64, end: u64) -> usize {
        if let Some((i, last)) = self
            .lanes
            .iter_mut()
            .enumerate()
            .find(|(_, last)| **last <= start)
        {
            *last = end;
            return i + 1;
        }
        self.lanes.push(end);
        self.lanes.len()
    }

    #[allow(clippy::too_many_arguments)]
    fn write(
        &mut self,
        cat: &str,
        name: &str,
        tid: usize,
        ts: u64,
        dur: Option<u64>,
        args: impl Serialize,
    ) {
        if self.error.is_some() {
            return;
        }
        let event = TraceEvent {
            cat,
            name,
            pid: self.pid,
            tid,
            ph: if dur.is_some() { "X" } else { "i" },
            s: dur.is_none().then_some("t"),
            ts,
            dur,
            args,
        };
        let mut write = || -> anyhow::Result<()> {
            if !self.first {
                self.out.write_all(b",")?;
            }
            serde_json::to_writer(&mut self.out, &event)?;
            Ok(())
        };
        self.error = write().err();
        self.first = false;
    }
}

#[derive(Serialize)]
struct TraceEvent<'a, T> {
    cat: &'a str,
    name: &'a str,
    pid: u32,
    tid: usize,
    ph: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    s: Option<&'static str>,
    ts: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    dur: Option<u64>,
    args: T,
}

#[derive(Serialize)]
struct EmptyArgs {}

#[derive(Serialize)]
struct InvocationArgs {
    success: bool,
}

#[derive(Serialize)]
struct ActionArgs<'a> {
    action_id: &'a str,
    target: &'a str,
    capability: &'a str,
    action_index: usize,
    identifier: Option<&'a str>,
    kind: &'a str,
    cache: &'static str,
    attempt: u32,
}

#[derive(Serialize)]
struct DependencyArgs<'a> {
    #[serde(flatten)]
    consumer: &'a ActionArgs<'a>,
    producer_action_ids: [&'a str; 1],
    producer_available_at_us: u64,
    edge_kind: &'static str,
}

fn action_id(scope: u64, id: &ProfileActionId) -> String {
    format!("{scope}:{}/{}#{}", id.target, id.capability, id.index)
}

const fn dependency_kind(kind: ProfileDependencyKind) -> &'static str {
    match kind {
        ProfileDependencyKind::Input => "input",
        ProfileDependencyKind::Batch => "batch",
        ProfileDependencyKind::Target => "target",
    }
}

const fn phase_name(phase: ProfilePhase) -> &'static str {
    match phase {
        ProfilePhase::Startup => "startup",
        ProfilePhase::GraphDiscovery => "graph_discovery",
        ProfilePhase::GraphLoading => "graph_loading",
        ProfilePhase::Analysis => "analysis",
        ProfilePhase::ReceiptValidation => "receipt_validation",
        ProfilePhase::Finalize => "finalize",
    }
}

const fn activity_name(activity: ProfileActivity) -> &'static str {
    match activity {
        ProfileActivity::Ready => "ready",
        ProfileActivity::Admission => "admission",
        ProfileActivity::ResourceQueue => "resource_queue",
        ProfileActivity::OutputLockWait => "output_lock_wait",
        ProfileActivity::Execution => "execution",
        ProfileActivity::ProviderExecution => "provider_execution",
        ProfileActivity::CacheRestore => "cache_restore",
        ProfileActivity::OutputCapture => "output_capture",
        ProfileActivity::Completed => "completed",
        ProfileActivity::InputWait => "input_wait",
    }
}

const fn cache_name(cache: ProfileCache) -> &'static str {
    match cache {
        ProfileCache::Hit => "hit",
        ProfileCache::Miss => "miss",
        ProfileCache::Bypass => "bypass",
        ProfileCache::Unknown => "unknown",
    }
}
