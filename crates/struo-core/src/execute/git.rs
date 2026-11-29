use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use crate::{Error, ExecutionPermit, RemoteIoLimits, Result, WorkspacePath};

mod local;
mod process;
mod tree;

#[cfg(test)]
mod tests;

fn invalid(reason: &str) -> Error {
    Error::FileAction {
        action: "git_acquire",
        path: String::new(),
        source: std::io::Error::other(reason),
    }
}

pub(super) fn validate_request(url: &str, revision: &str, submodules: &str) -> Result<()> {
    if !matches!(revision.len(), 40 | 64) || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("revision must be a full hexadecimal commit ID"));
    }
    if submodules != "reject" {
        return Err(invalid("only submodules = 'reject' is supported"));
    }
    validate_repository_url(url)
}

pub(super) fn validate_repository_url(url: &str) -> Result<()> {
    if url.chars().any(char::is_control) || url.contains('\\') {
        return Err(invalid("repository URL contains controls or backslashes"));
    }
    let parsed = reqwest::Url::parse(url).map_err(|_| invalid("invalid repository URL"))?;
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(invalid(
            "repository URLs cannot contain credentials, query strings or fragments",
        ));
    }
    match parsed.scheme() {
        "https" if parsed.host_str().is_some() => Ok(()),
        "file"
            if parsed.to_file_path().is_ok_and(|path| path.is_absolute())
                && parsed.host_str().is_none_or(|host| host == "localhost") =>
        {
            if parsed.as_str() != url {
                return Err(invalid(
                    "local repository URLs must use canonical URL spelling; normalization-changing URLs are unsupported",
                ));
            }
            Ok(())
        }
        _ => Err(invalid(
            "only anonymous HTTPS and absolute file:// repositories are supported",
        )),
    }
}

pub(super) async fn reference_response(
    url: &str,
    output: std::fs::File,
    max_bytes: u64,
    parent: &Path,
    lease: Option<ExecutionPermit>,
    output_owner: Arc<dyn Send + Sync>,
) -> Result<()> {
    validate_repository_url(url)?;
    let cancellation = CancellationToken::new();
    let _cancel_on_drop = cancellation.clone().drop_guard();
    let url = url.to_owned();
    let parent = parent.to_path_buf();
    tokio::spawn(async move {
        let _output_owner = output_owner;
        let limits = lease
            .as_ref()
            .map_or_else(RemoteIoLimits::default, ExecutionPermit::io_limits);
        let source_url = url.clone();
        let scratch = super::spawn_admitted(lease.as_ref(), move || {
            let parsed =
                reqwest::Url::parse(&source_url).map_err(|_| invalid("invalid repository URL"))?;
            if let Ok(source) = parsed.to_file_path() {
                local::validate_source(&source)?;
            }
            tempfile::Builder::new()
                .prefix(".struo-git-refs-")
                .tempdir_in(parent)
                .map_err(|_| invalid("cannot create reference staging"))
        })
        .await
        .map_err(|_| invalid("reference staging task failed"))??;
        let scratch = Arc::new(scratch);
        let git = process::Git::new(Arc::clone(&scratch), limits, cancellation, lease);
        git.references(&url, output, max_bytes).await
    })
    .await
    .map_err(|_| invalid("reference observation task failed"))?
}

pub(super) fn validate_workspace(
    url: &str,
    revision: &str,
    destination: &WorkspacePath,
    submodules: &str,
    workspace: &Path,
) -> Result<()> {
    validate_request(url, revision, submodules)?;
    if destination.as_str().is_empty() {
        return Err(invalid("destination must not be the workspace root"));
    }
    let output = destination.resolve(workspace);
    let root = workspace
        .canonicalize()
        .map_err(|_| invalid("workspace must exist"))?;
    let resolved = super::canonicalize_existing_prefix(&output);
    if !resolved.starts_with(&root) {
        return Err(invalid("destination escapes the workspace"));
    }
    let mut current = workspace.to_path_buf();
    for component in Path::new(destination.as_str()).components() {
        current.push(component);
        if std::fs::symlink_metadata(&current).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(invalid("destination cannot traverse a symbolic link"));
        }
    }
    let parsed = reqwest::Url::parse(url).map_err(|_| invalid("invalid repository URL"))?;
    if let Ok(source) = parsed.to_file_path() {
        local::reject_implicit_fallback(&source)?;
        let source = super::canonicalize_existing_prefix(&source);
        local::validate_source(&source)?;
        if source.starts_with(&resolved) || resolved.starts_with(&source) {
            return Err(invalid("repository and destination must not overlap"));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
pub(super) async fn acquire(
    url: &str,
    revision: &str,
    destination: &WorkspacePath,
    submodules: &str,
    workspace: &Path,
    lease: Option<&ExecutionPermit>,
) -> Result<()> {
    validate_workspace(url, revision, destination, submodules, workspace)?;
    tracing::debug!(
        destination = destination.as_str(),
        revision,
        "acquiring immutable Git source tree"
    );
    let cancellation = CancellationToken::new();
    let _cancel_on_drop = cancellation.clone().drop_guard();
    let url = url.to_string();
    let revision = revision.to_ascii_lowercase();
    let destination = destination.clone();
    let workspace = workspace.to_path_buf();
    let lease = lease.cloned();
    // The owner drains and reaps Git after caller cancellation before releasing admission.
    tokio::spawn(async move {
        let limits = lease
            .as_ref()
            .map_or_else(RemoteIoLimits::default, ExecutionPermit::io_limits);
        let staging = match &lease {
            Some(lease) => Some(tokio::select! {
                () = cancellation.cancelled() => return Err(invalid("acquisition cancelled")),
                permit = lease.acquire_staging(limits.max_staging_bytes) => permit?,
            }),
            None => None,
        };
        let lease = lease.map(|lease| lease.with_lifetime_owner(staging));
        if cancellation.is_cancelled() {
            return Err(invalid("acquisition cancelled"));
        }
        let destination_path = destination.resolve(&workspace);
        let parent = destination_path
            .parent()
            .ok_or_else(|| invalid("destination needs a parent"))?;
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|_| invalid("cannot create destination parent"))?;
        let parent = parent.to_path_buf();
        let scratch = super::spawn_admitted(lease.as_ref(), move || {
            tempfile::Builder::new()
                .prefix(".struo-git-")
                .tempdir_in(parent)
        })
        .await
        .map_err(|_| invalid("staging task failed"))?
        .map_err(|_| invalid("cannot create private staging"))?;
        let scratch = Arc::new(scratch);
        let git = process::Git::new(
            Arc::clone(&scratch),
            limits,
            cancellation.clone(),
            lease.clone(),
        );
        let repository = scratch.path().join("repository");
        tokio::fs::create_dir(&repository)
            .await
            .map_err(|_| invalid("cannot create private repository"))?;
        let format = if revision.len() == 64 {
            "--object-format=sha256"
        } else {
            "--object-format=sha1"
        };
        git.capture(
            &repository,
            &["init", "--bare", "--quiet", "--template=", format],
            limits.control_bytes(),
        )
        .await?;
        git.capture(
            &repository,
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                "--no-recurse-submodules",
                "--depth=1",
                "--",
                &url,
                &revision,
            ],
            limits.control_bytes(),
        )
        .await?;
        let kind = git
            .capture(
                &repository,
                &["cat-file", "-t", &revision],
                limits.control_bytes(),
            )
            .await?;
        if kind != b"commit\n" {
            return Err(invalid(
                "pinned object must itself be a commit, not a tag, tree or blob",
            ));
        }
        let actual = git
            .capture(
                &repository,
                &["rev-parse", "--verify", &revision],
                limits.control_bytes(),
            )
            .await?;
        if actual != format!("{revision}\n").as_bytes() {
            return Err(invalid("commit ID verification failed"));
        }
        git.capture(
            &repository,
            &[
                "fsck",
                "--strict",
                "--no-reflogs",
                "--no-dangling",
                &revision,
            ],
            limits.control_bytes(),
        )
        .await?;
        let output = scratch.path().join("output");
        tree::materialize(&git, &repository, &revision, &output, limits).await?;
        validate_workspace(&url, &revision, &destination, "reject", &workspace)?;
        publish(
            output,
            destination_path,
            Arc::clone(&scratch),
            cancellation,
            lease.as_ref(),
        )
        .await
    })
    .await
    .map_err(|_| invalid("acquisition task failed"))?
}

async fn publish(
    output: PathBuf,
    destination: PathBuf,
    scratch: Arc<tempfile::TempDir>,
    cancellation: CancellationToken,
    lease: Option<&ExecutionPermit>,
) -> Result<()> {
    super::spawn_admitted(lease, move || {
        if cancellation.is_cancelled() {
            return Err(invalid("acquisition cancelled"));
        }
        let _scratch = scratch;
        crate::directory_blob::publish_atomic_directory("git_acquire", &output, &destination)
    })
    .await
    .map_err(|_| invalid("publication task failed"))?
}
