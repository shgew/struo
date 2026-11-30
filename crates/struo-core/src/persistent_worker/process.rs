use std::{
    future::Future,
    io,
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Condvar, Mutex, PoisonError},
};

use struo_cas::CacheProvider;
use tempfile::TempDir;
use tokio::{
    io::{join, AsyncReadExt, Join},
    process::{ChildStdin, ChildStdout},
    runtime::Handle,
    sync::watch,
    time::{timeout_at, Instant},
};

use super::{Connection, Input, OutputExclusion, Request, Response};
use crate::{
    local::process_group::BlockingChild, Error, ExecutorResources, ResourcePermit, ResourcePool,
};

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

    fn scratch(&self) -> Arc<TempDir> {
        self.retained
            .0
            .as_ref()
            .and_then(|owned| owned.scratch.clone())
            .expect("checked stage has scratch")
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
    pub fn stop(self) -> io::Result<StoppedRequest> {
        self.stop_with_response().map(|(stopped, _)| stopped)
    }

    fn stop_with_response(mut self) -> io::Result<(StoppedRequest, Response)> {
        if let Err(error) = self.process.owned.get_mut().wait_for_exit() {
            return Err(self.process.owned.quarantine(error));
        }
        let stopped = StoppedRequest {
            retained: Owner(
                self.process.owned.0.take(),
                Arc::clone(&self.process.owned.1),
            ),
        };
        Ok((stopped, self.response))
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
    scratch: Option<Arc<TempDir>>,
    permit: ResourcePermit,
    request_permit: Option<ResourcePermit>,
    output_exclusion: Option<Arc<OutputExclusion>>,
}

struct Owner(Option<Owned>, Arc<Teardown>);

#[derive(Default)]
pub(super) struct Teardown {
    fatal: watch::Sender<Option<Arc<io::Error>>>,
    retained: Mutex<Vec<Owned>>,
    preparations: Mutex<Preparations>,
    drained: Condvar,
}

#[derive(Default)]
struct Preparations {
    closed: bool,
    active: usize,
}

struct Preparation(Arc<Teardown>);

struct Preparing {
    // Dispose of the worker (and publish any failure) before completing the token.
    worker: Process,
    registration: Preparation,
}

struct QueuedPreparation<T>(Arc<Mutex<Option<T>>>);

impl<T> Drop for QueuedPreparation<T> {
    fn drop(&mut self) {
        let unstarted = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(unstarted);
    }
}

impl Drop for Preparation {
    fn drop(&mut self) {
        let mut state = self
            .0
            .preparations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.active -= 1;
        if state.active == 0 {
            self.0.drained.notify_all();
        }
    }
}

impl Teardown {
    fn register_preparation(self: &Arc<Self>) -> io::Result<Preparation> {
        self.check()?;
        let mut state = self
            .preparations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if state.closed {
            return Err(io::Error::other("worker invocation is shutting down"));
        }
        state.active += 1;
        Ok(Preparation(Arc::clone(self)))
    }

    pub(super) fn drain_preparations(&self) {
        let mut state = self
            .preparations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.closed = true;
        drop(
            self.drained
                .wait_while(state, |state| state.active != 0)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }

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
                scratch: None,
                permit,
                request_permit,
                output_exclusion: None,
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
        self.owned.get_mut().stage = Some(stage);
        self.exchange_attached(cwd, arguments, inputs, outputs, deadline)
            .await
    }

    /// Prepare a private request root under the worker's admission, then
    /// exchange a frame under the same deadline. A cancelled or timed-out
    /// blocking preparation keeps the worker, stage and charges until it ends.
    /// The preparation callback must finish all writes before returning.
    ///
    /// # Errors
    /// Returns preparation, transport, teardown or timeout errors.
    /// # Panics
    /// Requires the spawning Tokio runtime with its time driver enabled.
    pub async fn exchange_staged(
        self,
        cwd: &str,
        arguments: &[&str],
        inputs: &[Input<'_>],
        outputs: &[&str],
        deadline: Instant,
        prepare: impl FnOnce(&Path) -> io::Result<()> + Send + 'static,
    ) -> io::Result<CompletedRequest> {
        self.prepare_stage(deadline, prepare)
            .await?
            .exchange_attached(cwd, arguments, inputs, outputs, deadline)
            .await
    }

    /// Run one uncached request and install its checked private outputs after
    /// reaping the trusted, childless adapter. Nonzero exits are not installed.
    /// The caller must acquire `output_exclusion` for all declared paths
    /// before worker admission, and supply the post-command input validation.
    /// This does not produce a reusable action result or producer proof.
    ///
    /// # Errors
    /// Returns an error on invalid admission, preparation, exchange, teardown,
    /// input validation, or output installation failure.
    /// # Panics
    /// Requires the spawning Tokio runtime with its time driver enabled.
    #[allow(clippy::too_many_arguments)]
    pub async fn exchange_checked(
        mut self,
        cwd: &str,
        arguments: &[&str],
        inputs: &[Input<'_>],
        deadline: Instant,
        prepare: impl FnOnce(&Path) -> io::Result<()> + Send + 'static,
        validate_inputs: impl FnOnce(&Path) -> io::Result<()> + Send + 'static,
        resources: &ExecutorResources,
        cache: &CacheProvider,
        output_exclusion: OutputExclusion,
    ) -> crate::Result<Response> {
        let output_exclusion = Arc::new(output_exclusion);
        let workspace = output_exclusion.workspace.as_path();
        let outputs = &output_exclusion.outputs;
        let failure = |source| Error::FileAction {
            action: "worker_output_handoff",
            path: workspace.display().to_string(),
            source,
        };
        let state = self.owned.get_mut();
        state.output_exclusion = Some(Arc::clone(&output_exclusion));
        let active = state.request_permit.as_ref().ok_or_else(|| {
            failure(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker has no active request grant",
            ))
        })?;
        let lease = resources.local_worker_lease(active).map_err(failure)?;
        self.connection.response_limit = u32::try_from(
            lease
                .io_limits()
                .max_response_bytes
                .min(u64::from(super::RESPONSE_BYTES)),
        )
        .expect("response is bounded by the protocol limit");
        let teardown = Arc::clone(&self.owned.1);
        let registration = teardown.register_preparation().map_err(failure)?;
        let names: Vec<_> = outputs.iter().map(crate::WorkspacePath::as_str).collect();
        let mut completed = self
            .exchange_staged(cwd, arguments, inputs, &names, deadline, prepare)
            .await
            .map_err(failure)?;
        let process = &mut completed.process;
        if let Err(error) = process.owned.get_mut().wait_for_exit() {
            return Err(failure(process.owned.quarantine(error)));
        }
        let channel = process
            .connection
            .channel
            .as_mut()
            .ok_or_else(|| failure(io::ErrorKind::BrokenPipe.into()))?;
        let mut trailing = [0];
        let count = timeout_at(deadline, channel.read(&mut trailing))
            .await
            .map_err(|_| failure(io::ErrorKind::TimedOut.into()))?
            .map_err(failure)?;
        if count != 0 {
            return Err(failure(io::Error::new(
                io::ErrorKind::InvalidData,
                "trailing data after worker response",
            )));
        }
        let (stopped, response) = completed.stop_with_response().map_err(failure)?;
        if response.exit_code != 0 {
            drop(stopped);
            teardown.check().map_err(failure)?;
            return Ok(response);
        }
        let scratch = stopped.scratch();
        let owner = validate_stage((stopped, registration), deadline, validate_inputs)
            .await
            .map_err(failure)?;
        teardown.check().map_err(failure)?;
        if Instant::now() >= deadline {
            return Err(failure(io::ErrorKind::TimedOut.into()));
        }
        let owner = Arc::new(Mutex::new(owner));
        let lease = lease.with_lifetime_owner(Arc::clone(&owner));
        let local_cache = cache.local_tier();
        let result = Box::pin(crate::resource_scope::with_execution_permit(
            lease.clone(),
            crate::remote::import_private_outputs_before(
                scratch,
                outputs,
                workspace,
                &local_cache,
                &lease,
                deadline,
                move |error| {
                    let _ = owner
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                        .retained
                        .quarantine(io::Error::new(error.kind(), error.to_string()));
                },
            ),
        ))
        .await;
        drop(lease);
        teardown.check().map_err(failure)?;
        result?;
        Ok(response)
    }

    async fn prepare_stage(
        self,
        deadline: Instant,
        prepare: impl FnOnce(&Path) -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        let teardown = Arc::clone(&self.owned.1);
        teardown.check()?;
        if Instant::now() >= deadline {
            self.retire()?;
            return Err(io::ErrorKind::TimedOut.into());
        }
        let registration = teardown.register_preparation()?;
        let queued = QueuedPreparation(Arc::new(Mutex::new(Some(Preparing {
            worker: self,
            registration,
        }))));
        let slot = Arc::clone(&queued.0);
        let work = tokio::task::spawn_blocking(move || -> io::Result<Preparing> {
            let Some(mut preparing) = slot.lock().unwrap_or_else(PoisonError::into_inner).take()
            else {
                return Err(io::ErrorKind::Interrupted.into());
            };
            preparing.worker.owned.1.check()?;
            if Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let owned = preparing.worker.owned.get_mut();
            let stage = owned.stage.insert(tempfile::tempdir()?);
            std::fs::create_dir(stage.path().join("root"))?;
            // The parent stage handles checked cleanup; the importer borrows this path.
            owned.scratch = Some(Arc::new(
                tempfile::Builder::new()
                    .prefix("scratch")
                    .rand_bytes(0)
                    .disable_cleanup(true)
                    .tempdir_in(stage.path())?,
            ));
            prepare(stage.path())?;
            Ok(preparing)
        });
        let result = teardown.run(timeout_at(deadline, work)).await;
        drop(queued);
        teardown.check()?;
        let result = result?;
        if Instant::now() >= deadline {
            drop(result);
            teardown.check()?;
            return Err(io::ErrorKind::TimedOut.into());
        }
        let Preparing {
            worker,
            registration,
        } = result
            .map_err(|error| io::Error::new(io::ErrorKind::TimedOut, error))?
            .map_err(io::Error::other)??;
        drop(registration);
        Ok(worker)
    }

    async fn exchange_attached(
        mut self,
        cwd: &str,
        arguments: &[&str],
        inputs: &[Input<'_>],
        outputs: &[&str],
        deadline: Instant,
    ) -> io::Result<CompletedRequest> {
        let teardown = Arc::clone(&self.owned.1);
        let stage = self.owned.get_mut().stage.as_ref().expect("stage attached");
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

async fn validate_stage(
    owner: (StoppedRequest, Preparation),
    deadline: Instant,
    validate: impl FnOnce(&Path) -> io::Result<()> + Send + 'static,
) -> io::Result<(StoppedRequest, Preparation)> {
    let teardown = Arc::clone(&owner.1 .0);
    let queued = QueuedPreparation(Arc::new(Mutex::new(Some(owner))));
    let slot = Arc::clone(&queued.0);
    let validation = tokio::task::spawn_blocking(move || {
        let owner = slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or(io::ErrorKind::Interrupted)?;
        owner.1 .0.check()?;
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        validate(owner.0.stage())?;
        Ok(owner)
    });
    let result = teardown.run(timeout_at(deadline, validation)).await;
    drop(queued);
    result?
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
        .map_err(io::Error::other)?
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
        self.scratch = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{persistent_worker::IdleWorkers, ResourceLimits, ResourceRequest};
    use std::sync::Arc;

    #[tokio::test]
    async fn cancelled_preparation_keeps_stage_and_admission_until_io_finishes() {
        let pool = Arc::new(ResourcePool::new(ResourceLimits::new(2, 4096)));
        let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
        let worker = workers
            .start(
                Command::new("sleep").arg("600"),
                2048,
                ResourceRequest::new(1, 1024),
            )
            .await
            .unwrap();
        let (started, mut writing) = tokio::sync::oneshot::channel();
        let (release, gate) = std::sync::mpsc::channel();
        let deadline = Instant::now() + std::time::Duration::from_secs(3);
        let mut work =
            Box::pin(
                worker.exchange_staged(".", &[], &[], &[], deadline, move |stage| {
                    started.send(stage.to_path_buf()).unwrap();
                    gate.recv().unwrap();
                    std::fs::write(stage.join("root/input"), b"copied")
                }),
            );
        let stage = tokio::select! {
            path = &mut writing => path.unwrap(),
            _ = &mut work => panic!("preparation completed before the writer was released"),
        };
        drop(work);
        assert!(matches!(
            futures::poll!(Box::pin(
                pool.acquire_required(ResourceRequest::new(1, 1024))
            )),
            std::task::Poll::Ready(Ok(_))
        ));
        assert!(futures::poll!(Box::pin(
            pool.acquire_required(ResourceRequest::new(2, 1024))
        ))
        .is_pending());
        assert!(futures::poll!(Box::pin(
            pool.acquire_required(ResourceRequest::new(1, 2048))
        ))
        .is_pending());
        let mut admission = Box::pin(pool.acquire_required(ResourceRequest::new(2, 4096)));
        assert!(futures::poll!(&mut admission).is_pending());
        assert!(stage.is_dir());
        release.send(()).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(3), admission)
            .await
            .unwrap()
            .unwrap();
        assert!(!stage.exists());
        workers.shutdown().unwrap();
    }

    #[tokio::test]
    async fn shutdown_waits_for_detached_preparation_to_publish_its_failure() {
        let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
        let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
        let worker = workers
            .start(
                Command::new("sleep").arg("600"),
                2048,
                ResourceRequest::new(1, 2048),
            )
            .await
            .unwrap();
        let teardown = Arc::clone(&worker.owned.1);
        let (started, mut writing) = tokio::sync::oneshot::channel();
        let (release, gate) = std::sync::mpsc::channel();
        let deadline = Instant::now() + std::time::Duration::from_secs(3);
        let mut work = Box::pin(
            worker.exchange_staged(".", &[], &[], &[], deadline, move |_| {
                started.send(()).unwrap();
                gate.recv().unwrap();
                FAIL_WAIT.set(true);
                Ok(())
            }),
        );
        tokio::select! {
            value = &mut writing => value.unwrap(),
            _ = &mut work => panic!("preparation completed before release"),
        }
        drop(work);
        let release_after_close = std::thread::spawn({
            let teardown = Arc::clone(&teardown);
            move || {
                let start = std::time::Instant::now();
                while !teardown.preparations.lock().unwrap().closed {
                    assert!(
                        start.elapsed() < std::time::Duration::from_secs(2),
                        "shutdown never closed registration"
                    );
                    std::thread::yield_now();
                }
                release.send(()).unwrap();
            }
        });
        let result = workers.shutdown();
        release_after_close.join().unwrap();
        assert!(
            matches!(result, Err(error) if error.to_string() == "injected worker wait failure")
        );
        assert!(pool.try_reserve_memory(1).is_none());
        teardown.recover_for_test();
    }

    #[test]
    fn shutdown_does_not_depend_on_a_cancelled_queued_preparation() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(1)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
            let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
            let (release, gate) = std::sync::mpsc::channel();
            let (done, finished) = std::sync::mpsc::channel();
            runtime.spawn_blocking(move || {
                let result = gate.recv_timeout(std::time::Duration::from_secs(3));
                done.send(result.is_ok()).unwrap();
            });
            let worker = workers
                .start(
                    Command::new("sleep").arg("600"),
                    2048,
                    ResourceRequest::new(1, 2048),
                )
                .await
                .unwrap();
            let mut work = Box::pin(worker.exchange_staged(
                ".",
                &[],
                &[],
                &[],
                Instant::now() + std::time::Duration::from_secs(6),
                |_| panic!("cancelled queued preparation must not run"),
            ));
            assert!(futures::poll!(&mut work).is_pending());
            drop(work);
            workers.shutdown().unwrap();
            let _ = release.send(());
            assert!(
                finished.recv().unwrap(),
                "shutdown waited for the blocking slot"
            );
        });
    }

    #[test]
    fn expired_preparation_does_not_return_an_ordinary_error() {
        tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(1)
            .enable_all()
            .build()
            .unwrap()
            .block_on(check_preparation_deadline());
    }

    async fn check_preparation_deadline() {
        for late in [false, true] {
            let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
            let workers = IdleWorkers::new(pool).unwrap();
            let worker = workers
                .start(
                    Command::new("sleep").arg("600"),
                    2048,
                    ResourceRequest::new(1, 2048),
                )
                .await
                .unwrap();
            let deadline = Instant::now() + std::time::Duration::from_secs(2);
            let (started, mut writing) = tokio::sync::oneshot::channel();
            let (release, gate) = std::sync::mpsc::channel();
            let mut work =
                Box::pin(
                    worker.exchange_staged(".", &[], &[], &[], deadline, move |_| {
                        started.send(()).unwrap();
                        gate.recv().unwrap();
                        Err(io::Error::from(io::ErrorKind::InvalidData))
                    }),
                );
            tokio::select! {
                value = &mut writing => value.unwrap(),
                _ = &mut work => panic!("preparation completed before release"),
            }
            if late {
                tokio::time::sleep_until(deadline).await;
            }
            release.send(()).unwrap();
            // The sole blocking slot cannot run this barrier before preparation completes.
            tokio::task::spawn_blocking(|| {}).await.unwrap();
            let Err(error) = work.await else {
                panic!("invalid preparation succeeded")
            };
            assert_eq!(
                error.kind(),
                if late {
                    io::ErrorKind::TimedOut
                } else {
                    io::ErrorKind::InvalidData
                }
            );
            workers.shutdown().unwrap();
        }
    }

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
