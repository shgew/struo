mod trace;

use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result};
use struo_core::events::profile::{PhaseSpan, ProfileEvent, ProfilePhase, ProfileSink};
use struo_core::RunEventBus;
use tempfile::NamedTempFile;

use self::trace::TraceWriter;

pub(crate) struct BuildProfile {
    path: PathBuf,
    start: Instant,
    sink: Arc<TraceSink>,
    next_scope: AtomicU64,
}

impl BuildProfile {
    pub(crate) fn open(path: PathBuf, start: Instant) -> Result<Self> {
        let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty());
        let file = NamedTempFile::new_in(parent.unwrap_or_else(|| Path::new(".")))
            .with_context(|| format!("opening build profile `{}`", path.display()))?;
        let writer = TraceWriter::new(BufWriter::new(file), start)?;
        Ok(Self {
            path,
            start,
            sink: Arc::new(TraceSink(Mutex::new(Some(writer)))),
            next_scope: AtomicU64::new(1),
        })
    }

    pub(crate) fn startup(&self) -> PhaseSpan<'_> {
        PhaseSpan::starting_at(self.sink.as_ref(), ProfilePhase::Startup, self.start)
    }

    pub(crate) fn phase(&self, phase: ProfilePhase) -> PhaseSpan<'_> {
        PhaseSpan::new(self.sink.as_ref(), phase)
    }

    pub(crate) fn attach(&self, bus: RunEventBus) -> RunEventBus {
        bus.with_profile(Arc::new(ScopedSink {
            sink: Arc::clone(&self.sink),
            scope: self.next_scope.fetch_add(1, Ordering::Relaxed),
        }))
    }

    pub(crate) fn finish(self, success: bool) -> Result<()> {
        let end = Instant::now();
        let save = || -> Result<()> {
            let writer = self.sink.0.lock().unwrap().take().unwrap();
            let file = writer.finish(end, success)?.into_inner()?;
            file.persist(&self.path)?;
            Ok(())
        };
        save().with_context(|| format!("writing build profile `{}`", self.path.display()))
    }
}

struct TraceSink(Mutex<Option<TraceWriter>>);

impl TraceSink {
    fn record_scoped(&self, scope: u64, event: ProfileEvent<'_>) {
        if let Some(writer) = self.0.lock().unwrap().as_mut() {
            writer.record(scope, event);
        }
    }
}

impl ProfileSink for TraceSink {
    fn record(&self, event: ProfileEvent<'_>) {
        self.record_scoped(0, event);
    }
}

struct ScopedSink {
    sink: Arc<TraceSink>,
    scope: u64,
}

impl ProfileSink for ScopedSink {
    fn record(&self, event: ProfileEvent<'_>) {
        self.sink.record_scoped(self.scope, event);
    }
}

#[cfg(test)]
mod tests;
