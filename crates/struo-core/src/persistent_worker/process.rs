use std::{
    io,
    path::Path,
    process::{Command, Stdio},
};

use tempfile::TempDir;
use tokio::{
    io::{join, Join},
    process::{ChildStdin, ChildStdout},
    runtime::Handle,
    time::{timeout_at, Instant},
};

use super::{Connection, Input, Request, Response};
use crate::{local::process_group::BlockingChild, ResourcePermit, ResourcePool};

/// An admitted, invocation-local process for the uncached synthetic pilot.
/// The adapter must not spawn children, retain request writers, or access a
/// request stage before receiving its frame. This is not a sandbox.
pub struct Process {
    connection: Connection<Join<ChildStdout, ChildStdin>>,
    owned: Option<Owned>,
}

/// A reply and its still-owned stage. Dropping it retires the worker before
/// removing the stage and releasing admission. A reply is not a write fence.
pub struct CompletedRequest {
    process: Process,
    response: Response,
}

impl CompletedRequest {
    #[must_use]
    pub fn response(&self) -> &Response {
        &self.response
    }

    /// # Panics
    /// Panics if the internal stage ownership invariant is broken.
    #[must_use]
    pub fn stage(&self) -> &Path {
        self.process
            .owned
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
        std::fs::remove_dir_all(self.stage())?;
        let _ = self
            .process
            .owned
            .as_mut()
            .and_then(|owned| owned.stage.take())
            .expect("completed request owns its stage")
            .keep();
        Ok(self.process)
    }
}

struct Owned {
    child: BlockingChild,
    stage: Option<TempDir>,
    permit: ResourcePermit,
    request_permit: Option<ResourcePermit>,
}

impl Process {
    pub(super) fn with_request_permit(mut self, permit: ResourcePermit) -> Self {
        self.owned
            .as_mut()
            .expect("live worker owns a process")
            .request_permit = Some(permit);
        self
    }

    pub(super) fn release_request_permit(&mut self) {
        drop(
            self.owned
                .as_mut()
                .expect("live worker owns a process")
                .request_permit
                .take(),
        );
    }

    pub(super) fn has_resident_permit(&self, pool: &std::sync::Arc<ResourcePool>) -> bool {
        let permit = &self
            .owned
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
    /// if process creation fails.
    ///
    /// # Panics
    /// Panics if called from a Tokio runtime without an I/O driver.
    pub fn spawn(command: &mut Command, permit: ResourcePermit) -> io::Result<Self> {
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
        let mut child = BlockingChild::spawn(command)?;
        let (reader, writer) = child.take_pipes();
        let reader = ChildStdout::from_std(reader)?;
        let writer = ChildStdin::from_std(writer)?;
        Ok(Self {
            connection: Connection::new(join(reader, writer)),
            owned: Some(Owned {
                child,
                stage: None,
                permit,
                request_permit: None,
            }),
        })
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
        let owned = self.owned.as_mut().expect("live worker owns a process");
        owned.stage = Some(stage);
        let stage = owned.stage.as_ref().expect("stage attached");
        let result = timeout_at(deadline, async {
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
        })
        .await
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
    /// Returns an error if removing the stage fails.
    pub fn retire(mut self) -> io::Result<()> {
        self.owned
            .take()
            .expect("live worker owns a process")
            .close()
    }
}

impl Owned {
    fn close(self) -> io::Result<()> {
        let Self {
            child,
            stage,
            permit,
            request_permit,
        } = self;
        drop(child);
        let result = stage.map_or(Ok(()), TempDir::close);
        drop(permit);
        drop(request_permit);
        result
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Some(owned) = self.owned.take() {
            if let Err(error) = owned.close() {
                tracing::warn!(kind = ?error.kind(), "failed to remove retired worker stage");
            }
        }
    }
}
