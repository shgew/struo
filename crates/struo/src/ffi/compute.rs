//! Remote execution across the C boundary.
//!
//! A submitted action runs on the shared runtime and is named by an
//! operation number, so a host never owns a pointer whose lifetime it must
//! track. Waiting takes a timeout, so a host can poll without blocking its
//! event loop for the length of a build. An operation is forgotten once a
//! wait returns its outcome or it is cancelled.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use struo_cas::ActionResult;
use tokio::task::JoinHandle;

use super::protocol::CacheSelection;
use crate::{
    digest_from_hex, CachePolicy, Compute, Error, Platform, RemoteAction, RemoteExecution, Run,
};

type Operation = JoinHandle<crate::Result<Run>>;

fn operations() -> &'static Mutex<HashMap<u64, Operation>> {
    static OPERATIONS: std::sync::OnceLock<Mutex<HashMap<u64, Operation>>> =
        std::sync::OnceLock::new();
    OPERATIONS.get_or_init(Mutex::default)
}

static NEXT_OPERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Deserialize)]
pub(super) struct SubmitRequest {
    #[serde(flatten)]
    cache: CacheSelection,
    /// Providers in order of preference. When empty, the workspace's
    /// execution provider, or the one named by `provider`, is used.
    #[serde(default)]
    pool: Vec<RemoteExecution>,
    provider: Option<String>,
    state_root: Option<PathBuf>,
    action: ActionRequest,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionRequest {
    argv: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    cwd: Option<String>,
    #[serde(default)]
    inputs: BTreeMap<String, String>,
    #[serde(default)]
    outputs: Vec<String>,
    cpus: Option<usize>,
    memory_bytes: Option<u64>,
    timeout_ms: Option<u64>,
    platform: Option<String>,
    #[serde(default)]
    cache_policy: CachePolicyRequest,
    #[serde(default)]
    accept_undeclared_size: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CachePolicyRequest {
    #[default]
    ReadWrite,
    WriteOnly,
    Off,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OperationRequest {
    operation: u64,
    #[serde(default)]
    timeout_ms: u64,
}

#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum OperationState {
    Running,
    Done {
        action_digest: String,
        placement: String,
        cached: bool,
        result: ActionResult,
    },
    Cancelled,
}

#[derive(Debug, Serialize)]
pub(super) struct Submitted {
    operation: u64,
}

pub(super) fn submit(request: SubmitRequest) -> crate::Result<Submitted> {
    let action = remote_action(request.action)?;
    let cache = super::cache_from_selection(CacheSelection {
        local_cache_root: request.cache.local_cache_root.clone(),
        workspace_root: request.cache.workspace_root.clone(),
    })?;
    let compute = if request.pool.is_empty() {
        let workspace = request.cache.workspace_root.ok_or_else(|| {
            Error::from(struo_cas::Error::InvalidConfig {
                provider: "sdk",
                message: "pass a pool of providers or a workspace_root to resolve one from".into(),
            })
        })?;
        Compute::from_workspace(workspace, request.provider.as_deref())?
    } else {
        Compute::new(request.pool)
    };
    let compute = match request.state_root {
        Some(root) => compute.with_state_root(root),
        None => compute,
    };
    let handle = super::runtime()?.spawn(async move { compute.run(&cache, action).await });
    let operation = NEXT_OPERATION.fetch_add(1, Ordering::Relaxed);
    operations()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(operation, handle);
    Ok(Submitted { operation })
}

pub(super) fn wait(request: &OperationRequest) -> crate::Result<OperationState> {
    let mut handle = take(request.operation)?;
    let finished = super::runtime()?.block_on(async {
        tokio::time::timeout(Duration::from_millis(request.timeout_ms), &mut handle)
            .await
            .ok()
    });
    match finished {
        None => {
            operations()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(request.operation, handle);
            Ok(OperationState::Running)
        }
        Some(Err(error)) if error.is_cancelled() => Ok(OperationState::Cancelled),
        Some(Err(error)) => Err(struo_cas::Error::Remote {
            provider: "sdk",
            operation: "compute",
            message: error.to_string(),
        }
        .into()),
        Some(Ok(run)) => {
            let run = run?;
            Ok(OperationState::Done {
                action_digest: run.action_digest.to_hex(),
                placement: run.placement,
                cached: run.cached,
                result: run.result,
            })
        }
    }
}

pub(super) fn cancel(request: &OperationRequest) -> crate::Result<OperationState> {
    take(request.operation)?.abort();
    Ok(OperationState::Cancelled)
}

fn take(operation: u64) -> crate::Result<Operation> {
    operations()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&operation)
        .ok_or_else(|| {
            struo_cas::Error::InvalidConfig {
                provider: "sdk",
                message: format!(
                    "operation {operation} is unknown, finished, or being waited on by another call"
                ),
            }
            .into()
        })
}

fn remote_action(request: ActionRequest) -> crate::Result<RemoteAction> {
    let mut action = RemoteAction::new(request.argv);
    for (name, value) in request.env {
        action = action.env(name, value);
    }
    if let Some(cwd) = request.cwd {
        action = action.cwd(cwd);
    }
    for (path, digest) in request.inputs {
        action = action.input(path, digest_from_hex(&digest)?);
    }
    for path in request.outputs {
        action = action.output(path);
    }
    if let Some(cpus) = request.cpus {
        action = action.cpus(cpus);
    }
    if request.accept_undeclared_size {
        action = action.accept_undeclared_size();
    }
    if let Some(bytes) = request.memory_bytes {
        action = action.memory_bytes(bytes);
    }
    if let Some(timeout) = request.timeout_ms {
        action = action.timeout(Duration::from_millis(timeout));
    }
    if let Some(platform) = request.platform {
        let parsed = Platform::parse(&platform).ok_or_else(|| {
            Error::from(struo_cas::Error::InvalidConfig {
                provider: "sdk",
                message: format!(
                    "platform `{platform}` must have the form os/arch, such as linux/aarch64"
                ),
            })
        })?;
        action = action.platform(parsed);
    }
    Ok(action.cache_policy(match request.cache_policy {
        CachePolicyRequest::ReadWrite => CachePolicy::ReadWrite,
        CachePolicyRequest::WriteOnly => CachePolicy::WriteOnly,
        CachePolicyRequest::Off => CachePolicy::Off,
    }))
}
