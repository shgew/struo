//! Workspace-private mutable execution state, with Linux writer-lifetime leases.
//!
//! Acquire an exclusive [`WorkspaceExecutionLease`] before opening state, and
//! retain it through output capture. Stateless readers acquire a shared lease.
//! The local executor passes the gate and active family leases to commands.
//! Commands are trusted: they must not close these descriptors, mark them
//! close-on-exec, or delegate writes to an unmanaged service. Descendants must
//! finish before committing a transaction. These are not sandbox guarantees.
//!
//! Unlike the RFC's supervisor, an inherited kernel lock waits for orphan
//! writers after client SIGKILL instead of eagerly cancelling them. No recovery
//! or eviction can pass the gate until those writers close their descriptors.
//! Only Linux is supported, with a local filesystem supporting flock and fsync.
//! Retention and growth reservations are not a hard filesystem quota. Callers
//! poll [`LocalStateTransaction::check_capacity`] during execution and stop and
//! reap writers on failure. This module does not spawn or cancel commands.

mod capacity;
mod lease;
mod manager;
mod records;

pub use lease::WorkspaceExecutionLease;
pub use manager::{LocalExecutionState, LocalStateTransaction};

#[cfg(any(
    target_os = "macos",
    all(feature = "linux-posix-spawn", target_os = "linux", target_env = "gnu")
))]
pub(crate) use lease::KernelLease;
pub(crate) use lease::{attach, inheritance};

/// Attach registered workspace and active family leases to a direct local
/// command. Call before spawning and drop the command builder before committing
/// state. Unregistered workspaces are unchanged. Trusted children must preserve
/// inherited descriptors for as long as they or their descendants can write.
pub fn inherit_workspace_execution_lease(
    workspace: &std::path::Path,
    command: &mut tokio::process::Command,
) -> std::io::Result<()> {
    attach(command, inheritance(workspace)?);
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
