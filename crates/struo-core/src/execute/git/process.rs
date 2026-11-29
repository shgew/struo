use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::local::process_group::GroupChild;
use crate::{ExecutionPermit, RemoteIoLimits, Result};

use super::invalid;

pub(super) struct Git {
    scratch: Arc<tempfile::TempDir>,
    limits: RemoteIoLimits,
    cancellation: CancellationToken,
    lease: Option<ExecutionPermit>,
    deadline: tokio::time::Instant,
}

impl Git {
    pub(super) fn new(
        scratch: Arc<tempfile::TempDir>,
        limits: RemoteIoLimits,
        cancellation: CancellationToken,
        lease: Option<ExecutionPermit>,
    ) -> Self {
        Self {
            scratch,
            limits,
            cancellation,
            lease,
            deadline: tokio::time::Instant::now() + limits.artifact_download_timeout,
        }
    }

    pub(super) async fn capture(
        &self,
        repository: &Path,
        args: &[&str],
        limit: u64,
    ) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.run(repository, args, &mut bytes, limit).await?;
        Ok(bytes)
    }

    pub(super) async fn references(
        &self,
        url: &str,
        output: std::fs::File,
        max_bytes: u64,
    ) -> Result<()> {
        let mut discard = tokio::io::sink();
        self.run(
            self.scratch.path(),
            &["init", "--bare", "--quiet", "--template="],
            &mut discard,
            self.limits.control_bytes(),
        )
        .await?;
        let mut output = tokio::fs::File::from_std(output);
        self.run(
            self.scratch.path(),
            &["ls-remote", "--symref", "--", url],
            &mut output,
            max_bytes,
        )
        .await?;
        output
            .flush()
            .await
            .map_err(|_| invalid("cannot flush reference response"))
    }

    pub(super) async fn blob(
        &self,
        repository: &Path,
        oid: &str,
        output: &Path,
        size: u64,
    ) -> Result<()> {
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output)
            .await
            .map_err(|_| invalid("cannot create source blob"))?;
        let actual = self
            .run(repository, &["cat-file", "blob", oid], &mut file, size)
            .await?;
        if actual != size {
            return Err(invalid("source blob length did not match its tree entry"));
        }
        file.flush()
            .await
            .map_err(|_| invalid("cannot flush source blob"))
    }

    async fn run<W: AsyncWrite + Unpin>(
        &self,
        repository: &Path,
        args: &[&str],
        output: &mut W,
        limit: u64,
    ) -> Result<u64> {
        if self.cancellation.is_cancelled() {
            return Err(invalid("acquisition cancelled"));
        }
        tracing::trace!(
            operation = args.first().copied().unwrap_or_default(),
            "running Git acquisition operation"
        );
        let mut command = self.command(repository);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        self.run_command(command, output, limit).await
    }

    async fn run_command<W: AsyncWrite + Unpin>(
        &self,
        mut command: Command,
        output: &mut W,
        limit: u64,
    ) -> Result<u64> {
        let mut child = GroupChild::spawn(&mut command).map_err(|_| invalid("cannot start Git"))?;
        let stdout = child
            .take_stdout()
            .ok_or_else(|| invalid("missing Git stdout"))?;
        let stderr = child
            .take_stderr()
            .ok_or_else(|| invalid("missing Git stderr"))?;
        let mut discard = tokio::io::sink();
        let streams = async {
            tokio::try_join!(
                copy_bounded(stdout, output, limit),
                copy_bounded(stderr, &mut discard, self.limits.control_bytes())
            )
            .map(|(bytes, _)| bytes)
        };
        let outcome = tokio::select! {
            biased;
            () = self.cancellation.cancelled() => Err(invalid("acquisition cancelled")),
            () = tokio::time::sleep_until(self.deadline) => Err(invalid("acquisition deadline exceeded")),
            result = self.monitor() => result.and(Err(invalid("staging monitor stopped"))),
            result = streams => result,
        };
        if outcome.is_err() {
            child.kill_group();
        }
        let status = tokio::select! {
            biased;
            () = self.cancellation.cancelled() => {
                child.kill_group();
                child.reap().await
            },
            () = tokio::time::sleep_until(self.deadline) => {
                child.kill_group();
                child.reap().await
            },
            status = child.reap() => status,
        }
        .map_err(|_| invalid("cannot reap Git"))?;
        let bytes = outcome?;
        if !status.success() {
            return Err(invalid(
                "Git acquisition command failed; check repository access and the exact commit",
            ));
        }
        self.check_staging().await?;
        Ok(bytes)
    }

    fn command(&self, repository: &Path) -> Command {
        let mut command = Command::new("git");
        command.env_clear();
        for key in ["PATH", "SystemRoot", "SYSTEMROOT"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        command
            .current_dir(repository)
            .env("HOME", self.scratch.path())
            .env("USERPROFILE", self.scratch.path())
            .env("XDG_CONFIG_HOME", self.scratch.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", null)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("LC_ALL", "C")
            .args([
                "-c",
                "protocol.allow=never",
                "-c",
                "protocol.https.allow=always",
                "-c",
                "protocol.file.allow=always",
                "-c",
                "credential.helper=",
                "-c",
                "http.extraHeader=",
                "-c",
                "http.followRedirects=false",
                "-c",
                "http.sslVerify=true",
                "-c",
                "core.hooksPath=",
                "-c",
                "fetch.fsckObjects=true",
                "-c",
                "transfer.fsckObjects=true",
                "-c",
                "fetch.recurseSubmodules=false",
                "-c",
                "gc.auto=0",
                "-c",
                "maintenance.auto=false",
            ]);
        command
    }

    async fn monitor(&self) -> Result<()> {
        loop {
            self.check_staging().await?;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    async fn check_staging(&self) -> Result<()> {
        let scratch = Arc::clone(&self.scratch);
        let limits = self.limits;
        super::super::spawn_admitted(self.lease.as_ref(), move || {
            staged_size(scratch.path(), limits)
        })
        .await
        .map_err(|_| invalid("staging monitor task failed"))?
    }
}

async fn copy_bounded<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    mut input: R,
    output: &mut W,
    limit: u64,
) -> Result<u64> {
    let mut bytes = 0_u64;
    let mut buffer = vec![0_u8; 16 * 1024];
    loop {
        let read = input
            .read(&mut buffer)
            .await
            .map_err(|_| invalid("cannot read Git stream"))?;
        if read == 0 {
            return Ok(bytes);
        }
        bytes = bytes.saturating_add(read as u64);
        if bytes > limit {
            return Err(invalid("Git stream byte limit exceeded"));
        }
        output
            .write_all(&buffer[..read])
            .await
            .map_err(|_| invalid("cannot write Git stream"))?;
    }
}

fn staged_size(root: &Path, limits: RemoteIoLimits) -> Result<()> {
    let mut directories = vec![root.to_path_buf()];
    let mut bytes = 0_u64;
    let mut entries = 0_usize;
    let mut metadata_bytes = 0_u64;
    while let Some(directory) = directories.pop() {
        let children = match std::fs::read_dir(directory) {
            Ok(children) => children,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(invalid("cannot inspect Git staging")),
        };
        for child in children {
            let child = child.map_err(|_| invalid("cannot inspect Git staging entry"))?;
            let metadata = match std::fs::symlink_metadata(child.path()) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Err(invalid("cannot inspect Git staging entry")),
            };
            entries = entries.saturating_add(1);
            bytes = bytes.saturating_add(metadata.len());
            if entries > limits.max_archive_entries || bytes > limits.max_staging_bytes {
                return Err(invalid("Git staging byte or entry limit exceeded"));
            }
            if metadata.is_dir() {
                metadata_bytes = metadata_bytes
                    .saturating_add(child.path().as_os_str().as_encoded_bytes().len() as u64);
                if metadata_bytes > limits.max_metadata_bytes / 4 {
                    return Err(invalid("Git staging directory metadata limit exceeded"));
                }
                directories.push(child.path());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
