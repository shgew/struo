//! What an execution provider can run, checked before an action is placed.
//!
//! Some adapters fit an oversized request to what they have: Tuist gives it
//! the largest VM the account holds, and Docker clamps it to the daemon. A
//! caller that must not run on less than it asked for checks these limits
//! first and places the action elsewhere when they fall short.

use struo_cas::CacheProvider;

use crate::{Executor, RemoteExecution, ResourceRequest, Result};

const GIB: u64 = 1024 * 1024 * 1024;

/// Largest action an execution provider runs. `None` means the provider
/// declares no limit on that axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExecutorLimits {
    pub max_cpu_slots: Option<usize>,
    pub max_memory_bytes: Option<u64>,
    pub max_timeout_ms: Option<u64>,
}

impl ExecutorLimits {
    /// Why `request` with `timeout_ms` does not fit, or `None` when it does.
    pub fn rejection(&self, request: &ResourceRequest, timeout_ms: Option<u64>) -> Option<String> {
        let mut reasons = Vec::new();
        if let Some(max) = self.max_cpu_slots.filter(|max| request.cpu_slots > *max) {
            reasons.push(format!(
                "{} CPUs requested, at most {max}",
                request.cpu_slots
            ));
        }
        if let Some(max) = self
            .max_memory_bytes
            .filter(|max| request.memory_bytes > *max)
        {
            reasons.push(format!(
                "{} bytes of memory requested, at most {max}",
                request.memory_bytes
            ));
        }
        match (self.max_timeout_ms, timeout_ms) {
            (Some(max), Some(timeout)) if timeout > max => {
                reasons.push(format!("{timeout} ms timeout requested, at most {max}"));
            }
            (Some(max), None) => {
                reasons.push(format!("no timeout requested, at most {max} ms"));
            }
            _ => {}
        }
        (!reasons.is_empty()).then(|| reasons.join("; "))
    }
}

/// Limits that need no network call, so placement can reject a provider
/// before connecting to it.
pub fn static_executor_limits(remote: &RemoteExecution) -> Result<ExecutorLimits> {
    Ok(match Executor::from_binding(remote)? {
        Executor::Tuist => ExecutorLimits {
            max_timeout_ms: Some(tuist_limits::MAX_TIMEOUT_MS),
            ..ExecutorLimits::default()
        },
        _ => ExecutorLimits::default(),
    })
}

/// Everything the provider reports, including limits read from its service.
pub async fn executor_limits(
    remote: &RemoteExecution,
    cache: &CacheProvider,
) -> Result<ExecutorLimits> {
    let limits = static_executor_limits(remote)?;
    Ok(match Executor::from_binding(remote)? {
        Executor::Tuist => {
            let CacheProvider::Tuist(tuist) = cache else {
                return Ok(limits);
            };
            let largest_gb =
                tuist_limits::largest_vm_gb(tuist.execution().await?.max_concurrency());
            ExecutorLimits {
                max_cpu_slots: Some(usize::try_from(largest_gb / 2).unwrap_or(usize::MAX)),
                max_memory_bytes: Some(largest_gb * GIB),
                ..limits
            }
        }
        Executor::Docker => {
            let host = super::docker::daemon_limits().await?;
            ExecutorLimits {
                max_cpu_slots: Some(host.cpu_slots),
                max_memory_bytes: Some(host.memory_bytes),
                ..limits
            }
        }
        _ => limits,
    })
}

/// Tuist worker limits, shared with its adapter.
pub(super) mod tuist_limits {
    /// Tuist workers refuse actions that declare a longer timeout.
    pub(in crate::remote) const MAX_TIMEOUT_MS: u64 = 10 * 60 * 1000;
    /// VM sizes workers offer, smallest first. Each has two vCPUs per 4 GB.
    pub(in crate::remote) const VM_MEMORY_SIZES_GB: [u64; 3] = [4, 8, 16];

    /// The largest VM an account whose concurrency is `max_concurrency` holds:
    /// one VM of `gb` takes `gb / 4` of it.
    pub(in crate::remote) fn largest_vm_gb(max_concurrency: usize) -> u64 {
        VM_MEMORY_SIZES_GB
            .iter()
            .copied()
            .rfind(|gb| usize::try_from(gb / 4).is_ok_and(|vms| vms <= max_concurrency))
            .unwrap_or(VM_MEMORY_SIZES_GB[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(cpus: usize, memory_bytes: u64) -> ResourceRequest {
        ResourceRequest {
            cpu_slots: cpus,
            memory_bytes,
            ..ResourceRequest::default()
        }
    }

    #[test]
    fn rejects_each_axis_past_its_limit_and_accepts_the_boundary() {
        let limits = ExecutorLimits {
            max_cpu_slots: Some(8),
            max_memory_bytes: Some(16 * GIB),
            max_timeout_ms: Some(600_000),
        };
        assert_eq!(limits.rejection(&request(8, 16 * GIB), Some(600_000)), None);
        let reason = limits
            .rejection(&request(9, 16 * GIB + 1), Some(600_001))
            .unwrap();
        assert!(reason.contains("9 CPUs"), "{reason}");
        assert!(reason.contains("memory"), "{reason}");
        assert!(reason.contains("600001 ms"), "{reason}");
        assert!(limits.rejection(&request(1, 0), None).is_some());
        assert_eq!(
            ExecutorLimits::default().rejection(&request(512, u64::MAX), None),
            None
        );
    }

    #[test]
    fn tuist_refuses_long_timeouts_without_connecting() {
        let mut remote = RemoteExecution::provider("ci");
        remote.executor = Some("tuist".into());
        remote.environment = Some("sha-0123456".into());
        let limits = static_executor_limits(&remote).unwrap();
        assert!(limits
            .rejection(&request(1, 0), Some(20 * 60_000))
            .is_some());
        let mut generic = RemoteExecution::provider("fleet");
        generic.executor = Some("reapi".into());
        assert_eq!(
            static_executor_limits(&generic).unwrap(),
            ExecutorLimits::default()
        );
    }
}
