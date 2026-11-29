use std::{
    collections::HashMap,
    fmt, io,
    process::Command,
    sync::{mpsc, Arc, Mutex, PoisonError},
    thread::{self, JoinHandle},
};

use struo_cas::Digest;

use super::Process;
use crate::{resources::EvictableCache, Error, ResourcePool, ResourceRequest, Result};

/// Invocation-local storage and admission for the trusted pilot. The caller
/// owns startup identity.
pub struct IdleWorkers {
    pool: Arc<ResourcePool>,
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
            cache,
            reaper: Some(reaper),
        })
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
        let (resident, active) = self.pool.acquire_worker(resident_bytes, request).await?;
        let program = command.get_program().to_owned();
        let worker = Process::spawn(command, resident).map_err(|source| Error::Spawn {
            program: program.to_string_lossy().into_owned(),
            source,
        })?;
        Ok(worker.with_request_permit(active))
    }

    /// Take an exclusive worker only if active admission is immediately
    /// available. A capacity miss leaves the worker evictable.
    ///
    /// # Errors
    /// Returns an error if there is a worker for the key and the request alone
    /// exceeds pool capacity.
    pub fn try_take(&self, key: Digest, request: ResourceRequest) -> Result<Option<Process>> {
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
    /// admission is waiting on memory or it lacks a resident-only permit from
    /// this pool. A previously parked worker for the same key is replaced.
    pub fn park(&self, key: Digest, mut worker: Process) {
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

impl Drop for IdleWorkers {
    fn drop(&mut self) {
        self.cache.evict();
        let _ = self.cache.retire.send(Retirement::Stop);
        if let Some(reaper) = self.reaper.take() {
            if reaper.join().is_err() {
                tracing::warn!("worker reaper panicked");
            }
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
