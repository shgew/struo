use std::{
    collections::HashMap,
    fmt,
    future::Future,
    io,
    process::Command,
    sync::{mpsc, Arc, Mutex, PoisonError},
    thread::{self, JoinHandle},
};

use struo_cas::Digest;

use super::{process::Teardown, Process};
use crate::{
    resources::EvictableCache, Error, ResourcePermit, ResourcePool, ResourceRequest, Result,
};

/// Invocation-local storage and admission for the trusted pilot. The caller
/// owns startup identity.
pub struct IdleWorkers {
    pool: Arc<ResourcePool>,
    teardown: Arc<Teardown>,
    cache: Arc<Cache>,
    reaper: Option<JoinHandle<()>>,
}

struct Cache {
    idle: Mutex<HashMap<Digest, Process>>,
    retire: mpsc::Sender<Retirement>,
}

enum Retirement {
    One(Process),
    Batch(HashMap<Digest, Process>),
    Stop,
}

impl IdleWorkers {
    /// Start the invocation's reaper before accepting workers. Dropping the
    /// registry drains retirement and may block; use it at invocation shutdown.
    ///
    /// # Errors
    /// Returns an error if the reaper thread cannot start.
    pub fn new(pool: Arc<ResourcePool>) -> io::Result<Self> {
        let (retire, retired) = mpsc::channel();
        let reaper = thread::Builder::new()
            .name("struo-worker-reaper".into())
            .spawn(move || {
                for item in retired {
                    match item {
                        Retirement::One(worker) => drop(worker),
                        Retirement::Batch(workers) => drop(workers),
                        Retirement::Stop => break,
                    }
                }
            })?;
        let cache = Arc::new(Cache {
            idle: Mutex::default(),
            retire,
        });
        pool.register_cache(&(Arc::clone(&cache) as Arc<dyn EvictableCache>));
        Ok(Self {
            pool,
            teardown: Arc::default(),
            cache,
            reaper: Some(reaper),
        })
    }

    #[cfg(test)]
    pub(super) fn teardown(&self) -> &Teardown {
        &self.teardown
    }

    pub(super) fn bind(&self, permit: &ResourcePermit) -> io::Result<Arc<Teardown>> {
        self.teardown.check()?;
        if !permit.belongs_to(&self.pool) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker permit belongs to a different resource pool",
            ));
        }
        Ok(Arc::clone(&self.teardown))
    }

    /// Run the trusted pilot's invocation work under its teardown monitor.
    /// Own all work and admission futures inside `work` so returning on a
    /// fatal notification drops them, including any queued resource tickets.
    /// A detached task or a plain `JoinHandle` does not provide this ownership.
    /// Call [`Self::shutdown`] after the final work to check idle teardown too.
    ///
    /// # Errors
    /// Returns the first terminal worker teardown error for this invocation.
    pub async fn run<T>(&self, work: impl Future<Output = T>) -> io::Result<T> {
        self.teardown.run(work).await
    }

    /// Synchronously drain idle retirement at invocation shutdown.
    /// First complete or drop all active worker and stopped-request handles.
    ///
    /// # Errors
    /// Returns the first terminal teardown failure, including failures first
    /// encountered while draining, or an error if the reaper panicked.
    pub fn shutdown(mut self) -> io::Result<()> {
        self.drain()
    }

    /// Admit resident memory and the first request as one grant before spawn.
    ///
    /// # Errors
    /// Returns an error for an invalid resident estimate, insufficient total
    /// capacity, or a failed spawn.
    pub async fn start(
        &self,
        command: &mut Command,
        resident_bytes: u64,
        request: ResourceRequest,
    ) -> Result<Process> {
        let spawn_error = |source| Error::Spawn {
            program: command.get_program().to_string_lossy().into_owned(),
            source,
        };
        if resident_bytes == 0 {
            return Err(spawn_error(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker resident estimate must be positive",
            )));
        }
        let (resident, active) = self
            .run(self.pool.acquire_worker(resident_bytes, request))
            .await
            .map_err(spawn_error)??;
        let program = command.get_program().to_owned();
        Process::spawn_admitted(command, resident, Some(active), Arc::clone(&self.teardown))
            .map_err(|source| Error::Spawn {
                program: program.to_string_lossy().into_owned(),
                source,
            })
    }

    /// Take an exclusive worker only if active admission is immediately
    /// available. A capacity miss leaves the worker evictable.
    ///
    /// # Errors
    /// Returns an error if there is a worker for the key and the request alone
    /// exceeds pool capacity.
    pub fn try_take(&self, key: Digest, request: ResourceRequest) -> Result<Option<Process>> {
        self.teardown.check().map_err(|source| Error::Spawn {
            program: "persistent worker".into(),
            source,
        })?;
        let mut idle = self
            .cache
            .idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !idle.contains_key(&key) {
            return Ok(None);
        }
        let Some(permit) = self.pool.try_acquire_worker_request(request)? else {
            return Ok(None);
        };
        let worker = idle
            .remove(&key)
            .expect("worker checked under the same lock");
        Ok(Some(worker.with_request_permit(permit)))
    }

    /// Keep at most one worker per identity. Retire a returning worker if
    /// admission is waiting on memory, it belongs to another invocation, or
    /// it lacks a resident-only permit. A previously parked worker for the same
    /// key is replaced.
    pub fn park(&self, key: Digest, mut worker: Process) {
        if !worker.belongs_to_invocation(&self.teardown) {
            return;
        }
        worker.release_request_permit();
        let failed_handoff = {
            let mut idle = self
                .cache
                .idle
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // A callback that ran while this worker was active could not see
            // it. A later callback uses this same lock and sees the insertion.
            let retiring = if !worker.has_resident_permit(&self.pool)
                || self.pool.has_queued_memory_pressure()
                || self.teardown.check().is_err()
            {
                Some(worker)
            } else {
                idle.insert(key, worker)
            };
            retiring.and_then(|worker| self.cache.retire.send(Retirement::One(worker)).err())
        };
        drop(failed_handoff);
    }
}

impl IdleWorkers {
    fn drain(&mut self) -> io::Result<()> {
        let Some(reaper) = self.reaper.take() else {
            return Ok(());
        };
        self.teardown.drain_preparations();
        self.cache.evict();
        let _ = self.cache.retire.send(Retirement::Stop);
        let joined = reaper.join();
        self.teardown.check()?;
        joined.map_err(|_| io::Error::other("worker reaper panicked"))
    }
}

impl Drop for IdleWorkers {
    fn drop(&mut self) {
        if let Err(error) = self.drain() {
            tracing::error!(kind = ?error.kind(), "worker shutdown failed");
        }
    }
}

impl fmt::Debug for Cache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdleWorkers").finish_non_exhaustive()
    }
}

impl EvictableCache for Cache {
    fn evict(&self) {
        let failed_handoff = {
            let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
            // Enqueue before unlocking so shutdown cannot overtake eviction.
            if idle.is_empty() {
                None
            } else {
                self.retire
                    .send(Retirement::Batch(std::mem::take(&mut *idle)))
                    .err()
            }
        };
        drop(failed_handoff);
    }
}
