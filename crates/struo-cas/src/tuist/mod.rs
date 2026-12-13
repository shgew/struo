mod auth;
mod cache;
mod file_body;
mod flights;
#[cfg(test)]
pub(crate) mod log_capture;
mod projects;
mod recovery;
pub(crate) mod redact;
mod retry;
mod retry_hint;
mod stall;
mod status;
#[cfg(test)]
pub(crate) mod test_env;

use reqwest::Url;

pub(crate) use flights::Flights;

use crate::{Error, Result};

pub use auth::{TuistAuth, TuistAuthPrompt, TUIST_APP_OAUTH_CLIENT_ID, TUIST_OAUTH_CLIENT_ID_ENV};
pub use cache::{Executed, TuistCache, TuistExecution, DEFAULT_EXECUTION_TIMEOUT};
pub use projects::{ProjectCreateError, RemoteProject, TuistProjects};

const PROVIDER_NAME: &str = "tuist";
const ENDPOINTS_PATH: &str = "api/cache/endpoints";

/// How to reach a generic Remote Execution API service, such as a Bazel
/// remote cache or remote execution fleet, without Tuist's discovery or login.
#[derive(Clone, PartialEq, Eq)]
pub struct ReapiConfig {
    /// gRPC endpoint, such as `grpcs://remote.example.com`.
    pub url: String,
    /// REAPI instance name sent with every request; empty by default.
    pub instance_name: String,
    /// gRPC metadata sent with every request, such as `authorization`.
    pub headers: Vec<(String, String)>,
    /// Absolute directory workers materialize each input root at, when the
    /// service fixes one. Without it, paths resolve relative to the input root.
    pub execution_root: Option<String>,
    /// Actions submitted at once.
    pub max_concurrency: usize,
    /// Name reported in errors and logs for this provider instance.
    pub provider_name: String,
    /// Read the cache without publishing local results to it.
    /// [`STRUO_CACHE_READ_ONLY_ENV`](crate::STRUO_CACHE_READ_ONLY_ENV) also
    /// sets it. Remote execution still uploads its inputs.
    pub read_only: bool,
}

impl ReapiConfig {
    /// gRPC metadata read from the environment: `token_env` becomes an
    /// `authorization: Bearer` header, and each `headers_env` entry maps a
    /// header name to the variable holding its value. A named variable that is
    /// unset or empty fails instead of sending an anonymous request.
    pub fn headers_from_env<'a>(
        token_env: Option<&str>,
        headers_env: impl IntoIterator<Item = (&'a String, &'a String)>,
    ) -> Result<Vec<(String, String)>> {
        let read = |name: &str| {
            env_token(name).ok_or_else(|| Error::InvalidConfig {
                provider: "reapi",
                message: format!("environment variable `{name}` is not set"),
            })
        };
        let mut headers = Vec::new();
        if let Some(name) = token_env {
            headers.push((
                "authorization".to_string(),
                format!("Bearer {}", read(name)?),
            ));
        }
        for (header, variable) in headers_env {
            headers.push((header.clone(), read(variable)?));
        }
        Ok(headers)
    }
}

/// Header values are credentials, so only their names are printed.
impl std::fmt::Debug for ReapiConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReapiConfig")
            .field("url", &redact::endpoint(&self.url))
            .field("instance_name", &self.instance_name)
            .field(
                "headers",
                &self
                    .headers
                    .iter()
                    .map(|(name, _)| name)
                    .collect::<Vec<_>>(),
            )
            .field("execution_root", &self.execution_root)
            .field("max_concurrency", &self.max_concurrency)
            .field("provider_name", &self.provider_name)
            .field("read_only", &self.read_only)
            .finish()
    }
}

/// How to reach a Tuist remote cache tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuistCacheConfig {
    /// Base URL of the Tuist server.
    pub url: String,
    /// Account handle the cache belongs to, when scoped to one.
    pub account: Option<String>,
    /// Project handle the cache belongs to, when scoped to one.
    pub project: Option<String>,
    /// OAuth client id to authenticate with, overriding the built-in one.
    pub oauth_client_id: Option<String>,
    /// Name reported in errors and logs for this provider instance.
    pub provider_name: String,
}

fn join_url(base: &str, path: &str) -> Result<Url> {
    let normalized = format!("{}/", base.trim_end_matches('/'));
    let url = Url::parse(&normalized).map_err(|source| Error::InvalidConfig {
        provider: PROVIDER_NAME,
        message: format!("invalid URL `{base}`: {source}"),
    })?;
    url.join(path.trim_start_matches('/'))
        .map_err(|source| Error::InvalidConfig {
            provider: PROVIDER_NAME,
            message: format!("invalid URL path `{path}`: {source}"),
        })
}

fn env_token(name: &str) -> Option<String> {
    std::env::var(name).ok().and_then(|token| {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

async fn remote_status_message(response: reqwest::Response) -> String {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if body.trim().is_empty() {
        format!("HTTP {}", status.as_u16())
    } else {
        format!("HTTP {}: {}", status.as_u16(), body.trim())
    }
}
