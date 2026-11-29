use std::{
    future::Future,
    io,
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

use tempfile::TempDir;
use tokio::{
    io::{join, Join},
    process::{ChildStdin, ChildStdout},
    runtime::Handle,
    sync::watch,
    time::{timeout_at, Instant},
};

use super::{Connection, Input, Request, Response};
use crate::{local::process_group::BlockingChild, ResourcePermit, ResourcePool};

/// An admitted, invocation-local process for the uncached synthetic pilot.
/// The adapter must not spawn children, retain request writers, or access a
/// request stage before receiving its frame. This is not a sandbox.
pub struct Process {
    connection: Connection<Join<ChildStdout, ChildStdin>>,
    owned: Owner,
}

/// A reply and its still-owned stage. Dropping it retires the worker before
/// removing the stage and releasing admission. A reply is not a write fence.
pub struct CompletedRequest {
    process: Process,
    response: Response,
}

/// A stage retained after the trusted childless adapter has been reaped.
/// The stage is removed before its admission is released.
pub struct StoppedRequest {
    retained: Owner,
}

impl StoppedRequest {
    /// # Panics
    /// Panics if the internal stage ownership invariant is broken.
    #[must_use]
    pub fn stage(&self) -> &Path {
        self.retained
            .0
            .as_ref()
            .and_then(|owned| owned.stage.as_ref())
            .expect("stopped request owns its stage")
            .path()
    }
}

impl CompletedRequest {
    #[must_use]
    pub fn response(&self) -> &Response {
        &self.response
    }

    /// Stop the trusted childless adapter and wait for confirmed leader exit
    /// before handing off the stage. This blocks and does not prove that any
    /// detached descendants or inherited writers are gone.
    ///
    /// # Errors
    /// Returns a wait error without handing off the stage.
    /// # Panics
    /// Panics if the internal stage ownership invariant is broken.
    pub fn stop(mut self) -> io::Result<StoppedRequest> {
        if let Err(error) = self.process.owned.get_mut().wait_for_exit() {
            return Err(self.process.owned.quarantine(error));
        }
        Ok(StoppedRequest {
            retained: Owner(
                self.process.owned.0.take(),
                Arc::clone(&self.process.owned.1),
            ),
        })
    }

    /// # Panics
    /// Panics if the internal stage ownership invariant is broken.
    #[must_use]
    pub fn stage(&self) -> &Path {
        self.process
            .owned
            .0
            .as_ref()
            .and_then(|owned| owned.stage.as_ref())
            .expect("completed request owns its stage")
            .path()
    }

    /// Remove the stage and return the process for reuse. Only call after
    /// establishing writer quiescence and completing stage inspection.
    ///
    /// # Errors
    /// Returns an error if cleanup fails, and retires the process.
    /// # Panics
    /// Panics if the internal stage ownership invariant is broken.
    pub fn finish(mut self) -> io::Result<Process> {
        if let Err(error) = self.process.owned.get_mut().remove_stage() {
            let error = Arc::new(error);
            self.process.owned.1.publish(&error);
            let _ = self.process.owned.get_mut().wait_for_exit();
            return Err(self.process.owned.quarantine_shared(error));
        }
        Ok(self.process)
    }
}

struct Owned {
    child: Option<BlockingChild>,
    stage: Option<TempDir>,
    permit: ResourcePermit,
    request_permit: Option<ResourcePermit>,
}

struct Owner(Option<Owned>, Arc<Teardown>);

#[derive(Default)]
pub(super) struct Teardown {
    fatal: watch::Sender<Option<Arc<io::Error>>>,
    retained: Mutex<Vec<Owned>>,
}

impl Teardown {
    pub(super) fn check(&self) -> io::Result<()> {
        self.fatal.borrow().as_ref().map_or(Ok(()), |error| {
            Err(io::Error::new(error.kind(), Arc::clone(error)))
        })
    }

    pub(super) async fn run<T>(&self, work: impl Future<Output = T>) -> io::Result<T> {
        let mut fatal = self.fatal.subscribe();
        let notification = async {
            let error = fatal
                .wait_for(Option::is_some)
                .await
                .expect("teardown owns the fatal sender");
            Arc::clone(error.as_ref().expect("fatal error is set"))
        };
        tokio::select! {
            biased;
            error = notification => Err(io::Error::new(error.kind(), error)),
            value = work => {
                self.check()?;
                Ok(value)
            }
        }
    }

    fn publish(&self, error: &Arc<io::Error>) {
        self.fatal.send_if_modified(|first| {
            if first.is_some() {
                return false;
            }
            *first = Some(Arc::clone(error));
            true
        });
    }

    #[cfg(test)]
    fn recover_for_test(&self) {
        let retained = std::mem::take(&mut *self.retained.lock().unwrap());
        for mut owned in retained {
            owned.wait_for_exit().unwrap();
            owned.remove_stage().unwrap();
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let retained = self
            .retained
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        // There is no safe retry after an ambiguous cleanup, even after the invocation ends.
        if !retained.is_empty() {
            let _ = Box::leak(std::mem::take(retained).into_boxed_slice());
        }
    }
}

impl Owner {
    fn get_mut(&mut self) -> &mut Owned {
        self.0.as_mut().expect("live worker owns a process")
    }

    fn close(&mut self) -> io::Result<()> {
        if let Some(owned) = &mut self.0 {
            if let Err(error) = owned.wait_for_exit().and_then(|()| owned.remove_stage()) {
                return Err(self.quarantine(error));
            }
            self.0 = None;
        }
        Ok(())
    }

    fn quarantine(&mut self, error: io::Error) -> io::Error {
        self.quarantine_shared(Arc::new(error))
    }

    fn quarantine_shared(&mut self, error: Arc<io::Error>) -> io::Error {
        let owned = self
            .0
            .take()
            .expect("failed worker still owns its resources");
        let mut retained = self
            .1
            .retained
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        retained.push(owned);
        self.1.publish(&error);
        io::Error::new(error.kind(), error)
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
thread_local! {
    static FAIL_WAIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Process {
    pub(super) fn with_request_permit(mut self, permit: ResourcePermit) -> Self {
        self.owned.get_mut().request_permit = Some(permit);
        self
    }

    pub(super) fn release_request_permit(&mut self) {
        drop(self.owned.get_mut().request_permit.take());
    }

    pub(super) fn belongs_to_invocation(&self, teardown: &Arc<Teardown>) -> bool {
        Arc::ptr_eq(&self.owned.1, teardown)
    }

    pub(super) fn has_resident_permit(&self, pool: &std::sync::Arc<ResourcePool>) -> bool {
        let permit = &self
            .owned
            .0
            .as_ref()
            .expect("live worker owns a process")
            .permit;
        let request = permit.request();
        permit.belongs_to(pool)
            && request.memory_bytes != 0
            && request.cpu_slots == 0
            && request.slots.is_empty()
    }

    /// Spawn a trusted pilot adapter with admission already reserved. The
    /// reservation remains charged between requests and during retirement.
    /// Call from a live Tokio runtime configured with I/O and time enabled.
    ///
    /// # Errors
    /// Returns an error outside a Tokio runtime, for a shared reservation, or
    /// if process creation fails, the permit belongs to another pool, or the
    /// invocation has already recorded a terminal teardown failure.
    ///
    /// # Panics
    /// Panics if called from a Tokio runtime without an I/O driver.
    pub fn spawn(
        command: &mut Command,
        permit: ResourcePermit,
        invocation: &super::IdleWorkers,
    ) -> io::Result<Self> {
        let teardown = invocation.bind(&permit)?;
        Self::spawn_admitted(command, permit, None, teardown)
    }

    pub(super) fn spawn_admitted(
        command: &mut Command,
        permit: ResourcePermit,
        request_permit: Option<ResourcePermit>,
        teardown: Arc<Teardown>,
    ) -> io::Result<Self> {
        Handle::try_current().map_err(io::Error::other)?;
        if !permit.is_exclusive() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker reservation must be exclusive",
            ));
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut owned = Owner(
            Some(Owned {
                child: Some(BlockingChild::spawn(command)?),
                stage: None,
                permit,
                request_permit,
            }),
            teardown,
        );
        let (reader, writer) = owned
            .get_mut()
            .child
            .as_mut()
            .expect("new worker owns its child")
            .take_pipes();
        let connection = ChildStdout::from_std(reader)
            .and_then(|reader| Ok(Connection::new(join(reader, ChildStdin::from_std(writer)?))));
        let connection = match connection {
            Ok(connection) => connection,
            Err(error) => {
                owned.close()?;
                return Err(error);
            }
        };
        Ok(Self { connection, owned })
    }

    /// Exchange one request under its existing deadline. The caller prepares
    /// `root` and `scratch` inside the stage before submission. Keep ownership
    /// of the stage through inspection. Cancellation after the first poll
    /// retires the process with its stage; before polling, no stage is sent.
    /// The deadline bounds response acceptance, not the wait for teardown.
    ///
    /// # Errors
    /// Returns preparation, transport, or timeout errors after retirement.
    ///
    /// # Panics
    /// The future must be polled on the spawning runtime with its time driver
    /// enabled; Tokio panics when creating a timeout without a time driver.
    pub async fn exchange(
        mut self,
        stage: TempDir,
        cwd: &str,
        arguments: &[&str],
        inputs: &[Input<'_>],
        outputs: &[&str],
        deadline: Instant,
    ) -> io::Result<CompletedRequest> {
        let teardown = Arc::clone(&self.owned.1);
        let owned = self.owned.get_mut();
        owned.stage = Some(stage);
        let stage = owned.stage.as_ref().expect("stage attached");
        let result = teardown
            .run(timeout_at(deadline, async {
                let root = stage.path().join("root");
                let scratch = stage.path().join("scratch");
                if Instant::now() >= deadline {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                let utf8 = |path: &std::path::Path| {
                    path.to_str().map(str::to_owned).ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "worker stage path must be UTF-8",
                        )
                    })
                };
                let response = self
                    .connection
                    .exchange(&Request {
                        root: &utf8(&root)?,
                        cwd,
                        scratch: &utf8(&scratch)?,
                        arguments,
                        inputs,
                        outputs,
                    })
                    .await?;
                if Instant::now() >= deadline {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                Ok(response)
            }))
            .await?
            .unwrap_or_else(|error| Err(io::Error::new(io::ErrorKind::TimedOut, error)));
        match result {
            Ok(response) => Ok(CompletedRequest {
                process: self,
                response,
            }),
            Err(error) => {
                self.retire()?;
                Err(error)
            }
        }
    }

    /// Stop the pilot synchronously. This and `Drop` may block while reaping
    /// the leader and removing the stage. Neither needs a live Tokio runtime.
    ///
    /// # Errors
    /// Returns an error if exit is unconfirmed or removing the stage fails.
    pub fn retire(mut self) -> io::Result<()> {
        self.owned.close()
    }
}

impl Owned {
    fn wait_for_exit(&mut self) -> io::Result<()> {
        if let Some(child) = &mut self.child {
            #[cfg(test)]
            if FAIL_WAIT.replace(false) {
                return Err(io::Error::other("injected worker wait failure"));
            }
            child.stop_and_wait()?;
            self.child = None;
        }
        Ok(())
    }

    fn remove_stage(&mut self) -> io::Result<()> {
        self.stage
            .as_ref()
            .map_or(Ok(()), |stage| std::fs::remove_dir_all(stage.path()))?;
        if let Some(stage) = self.stage.take() {
            let _ = stage.keep();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{persistent_worker::IdleWorkers, ResourceLimits, ResourceRequest};
    use std::sync::Arc;

    #[tokio::test]
    async fn direct_worker_drop_notifies_its_invocation_and_withdraws_the_waiter() {
        let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
        let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
        let worker = Process::spawn(
            Command::new("sleep").arg("600"),
            pool.try_reserve_memory(2048).unwrap(),
            &workers,
        )
        .unwrap();
        let mut waiter =
            Box::pin(workers.run(pool.acquire_required(ResourceRequest::new(1, 4096))));
        assert!(futures::poll!(&mut waiter).is_pending());
        FAIL_WAIT.set(true);
        drop(worker);
        let result = tokio::time::timeout(std::time::Duration::from_secs(2), waiter)
            .await
            .unwrap();
        assert!(
            matches!(result, Err(error) if error.to_string() == "injected worker wait failure")
        );
        assert!(futures::poll!(Box::pin(
            pool.acquire_required(ResourceRequest::new(1, 1024))
        ))
        .is_ready());
        assert!(futures::poll!(Box::pin(
            pool.acquire_required(ResourceRequest::new(1, 4096))
        ))
        .is_pending());
        workers.teardown().recover_for_test();
    }

    #[tokio::test]
    async fn cancelling_work_can_report_another_failure_without_replacing_the_first() {
        let pool = Arc::new(ResourcePool::new(ResourceLimits::new(2, 4096)));
        let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
        let mut command = Command::new("sleep");
        command.arg("600");
        let first = workers
            .start(&mut command, 1024, ResourceRequest::new(1, 1024))
            .await
            .unwrap();
        let second = workers
            .start(&mut command, 1024, ResourceRequest::new(1, 1024))
            .await
            .unwrap();
        let mut work = Box::pin(workers.run(async move {
            let _worker = second;
            std::future::pending::<()>().await;
        }));
        assert!(futures::poll!(&mut work).is_pending());
        FAIL_WAIT.set(true);
        assert!(first.retire().is_err());
        FAIL_WAIT.set(true);
        let error = work.await.unwrap_err();
        assert_eq!(error.to_string(), "injected worker wait failure");
        assert_eq!(workers.teardown().retained.lock().unwrap().len(), 2);
        workers.teardown().recover_for_test();
    }

    #[tokio::test]
    async fn shutdown_reports_failure_discovered_during_idle_drain() {
        let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
        let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
        let mut worker = workers
            .start(
                Command::new("sleep").arg("600"),
                2048,
                ResourceRequest::new(1, 2048),
            )
            .await
            .unwrap();
        let teardown = Arc::clone(&worker.owned.1);
        let parent = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir_in(parent.path()).unwrap();
        let path = stage.path().to_owned();
        let moved = parent.path().join("moved");
        std::fs::rename(&path, &moved).unwrap();
        worker.owned.get_mut().stage = Some(stage);
        workers.park(struo_cas::Digest::from_bytes([1; 32]), worker);
        workers.run(std::future::ready(())).await.unwrap();
        assert_eq!(
            workers.shutdown().unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        std::fs::rename(moved, path).unwrap();
        teardown.recover_for_test();
    }

    #[tokio::test]
    async fn queued_admission_is_cancelled_only_on_fatal_retirement() {
        for fail in [false, true] {
            let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
            let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
            let key = struo_cas::Digest::from_bytes([1; 32]);
            let mut worker = workers
                .start(
                    Command::new("sleep").arg("600"),
                    2048,
                    ResourceRequest::new(1, 2048),
                )
                .await
                .unwrap();
            let parent = tempfile::tempdir().unwrap();
            let stage = tempfile::tempdir_in(parent.path()).unwrap();
            let path = stage.path().to_owned();
            let saved = parent.path().join("saved");
            if fail {
                std::fs::rename(&path, &saved).unwrap();
            }
            worker.owned.0.as_mut().unwrap().stage = Some(stage);
            let mut waiter =
                Box::pin(workers.run(pool.acquire_required(ResourceRequest::new(1, 4096))));
            assert!(futures::poll!(&mut waiter).is_pending());
            workers.park(key, worker);
            let result = tokio::time::timeout(std::time::Duration::from_secs(2), waiter)
                .await
                .unwrap();
            if fail {
                assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::NotFound));
                assert!(futures::poll!(Box::pin(
                    pool.acquire_required(ResourceRequest::new(1, 4096))
                ))
                .is_pending());
                assert!(futures::poll!(Box::pin(
                    pool.acquire_required(ResourceRequest::new(1, 1024))
                ))
                .is_ready());
                std::fs::rename(&saved, &path).unwrap();
                workers.teardown().recover_for_test();
                assert!(futures::poll!(Box::pin(
                    pool.acquire_required(ResourceRequest::new(1, 4096))
                ))
                .is_ready());
            } else {
                assert!(matches!(result, Ok(Ok(_))));
                assert!(!path.exists());
            }
        }
    }

    #[test]
    fn setup_panic_cannot_release_split_admission_when_wait_fails() {
        use futures::FutureExt as _;

        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
        let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
        runtime.block_on(async {
            let mut command = Command::new("sleep");
            command.arg("600");
            FAIL_WAIT.set(true);
            let start = workers.start(&mut command, 2560, ResourceRequest::new(1, 1536));
            assert!(std::panic::AssertUnwindSafe(start)
                .catch_unwind()
                .await
                .is_err());
            assert!(pool.try_reserve_memory(1).is_none());
            assert!(workers.run(std::future::ready(())).await.is_err());
            workers.teardown().recover_for_test();
            assert!(futures::poll!(Box::pin(
                pool.acquire_required(ResourceRequest::new(1, 4096))
            ))
            .is_ready());
        });
    }

    #[tokio::test]
    async fn unconfirmed_exit_cannot_handoff_or_release_the_stage() {
        assert_teardown_retains_admission(true).await;
    }

    #[tokio::test]
    async fn failed_stage_removal_cannot_release_admission() {
        assert_teardown_retains_admission(false).await;
    }

    async fn assert_teardown_retains_admission(fail_wait: bool) {
        let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
        let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
        let mut process = workers
            .start(
                Command::new("sleep").arg("600"),
                2560,
                ResourceRequest::new(1, 1536),
            )
            .await
            .unwrap();
        let parent = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir_in(parent.path()).unwrap();
        let path = stage.path().to_owned();
        process.owned.get_mut().stage = Some(stage);
        let completed = CompletedRequest {
            process,
            response: Response {
                version: 1,
                request_id: std::num::NonZeroU32::MIN,
                exit_code: 0,
                diagnostics: String::new(),
            },
        };
        let moved_stage = parent.path().join("saved");
        if fail_wait {
            FAIL_WAIT.set(true);
            let result = completed.stop();
            FAIL_WAIT.set(false);
            assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Other));
        } else {
            let stopped = completed.stop().unwrap();
            std::fs::rename(&path, &moved_stage).unwrap();
            std::fs::write(&path, "blocks removal as a directory").unwrap();
            drop(stopped);
        }
        assert!(path.exists());
        assert!(pool.try_reserve_memory(1).is_none());
        assert!(
            futures::poll!(Box::pin(pool.acquire_required(ResourceRequest::new(1, 0))))
                .is_pending()
        );

        let fatal = workers.run(std::future::ready(())).await.unwrap_err();
        assert_eq!(
            fatal.kind(),
            if fail_wait {
                io::ErrorKind::Other
            } else {
                io::ErrorKind::NotADirectory
            }
        );
        if !fail_wait {
            std::fs::remove_file(&path).unwrap();
            std::fs::rename(moved_stage, &path).unwrap();
        }
        workers.teardown().recover_for_test();
        assert!(!path.exists());
        assert!(futures::poll!(Box::pin(
            pool.acquire_required(ResourceRequest::new(1, 4096))
        ))
        .is_ready());
    }
}
