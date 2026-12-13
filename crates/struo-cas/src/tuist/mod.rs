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
    /// Request headers read from the environment: `token_env` becomes an
    /// `authorization: Bearer` header, `username_env` and `password_env` an
    /// `authorization: Basic` one, and each `headers_env` entry maps a header
    /// name to the variable holding its value. A named variable that is unset
    /// or empty fails instead of sending an anonymous request.
    pub fn headers_from_env<'a>(
        token_env: Option<&str>,
        username_env: Option<&str>,
        password_env: Option<&str>,
        headers_env: impl IntoIterator<Item = (&'a String, &'a String)>,
    ) -> Result<Vec<(String, String)>> {
        Self::headers_from_lookup(
            token_env,
            username_env,
            password_env,
            headers_env,
            env_token,
        )
    }

    fn headers_from_lookup<'a>(
        token_env: Option<&str>,
        username_env: Option<&str>,
        password_env: Option<&str>,
        headers_env: impl IntoIterator<Item = (&'a String, &'a String)>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Vec<(String, String)>> {
        let invalid = |message: String| Error::InvalidConfig {
            provider: "reapi",
            message,
        };
        let read = |name: &str| {
            lookup(name).ok_or_else(|| invalid(format!("environment variable `{name}` is not set")))
        };
        let mut headers = Vec::new();
        match (token_env, username_env, password_env) {
            (None, None, None) => {}
            (Some(token), None, None) => {
                headers.push((
                    "authorization".to_string(),
                    format!("Bearer {}", read(token)?),
                ));
            }
            (None, Some(username), Some(password)) => {
                use base64::Engine as _;
                let pair = format!("{}:{}", read(username)?, read(password)?);
                headers.push((
                    "authorization".to_string(),
                    format!(
                        "Basic {}",
                        base64::engine::general_purpose::STANDARD.encode(pair)
                    ),
                ));
            }
            (Some(_), _, _) => {
                return Err(invalid(
                    "set `token_env` or `username_env` and `password_env`, not both".into(),
                ))
            }
            _ => {
                return Err(invalid(
                    "`username_env` and `password_env` must be set together".into(),
                ))
            }
        }
        for (header, variable) in headers_env {
            if !headers.is_empty() && header.eq_ignore_ascii_case("authorization") {
                return Err(invalid(
                    "`headers_env` sets `authorization`, which the credential fields already send"
                        .into(),
                ));
            }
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

#[cfg(test)]
mod reapi_header_tests {
    use super::ReapiConfig;
    use std::collections::BTreeMap;

    fn headers(
        token: Option<&str>,
        username: Option<&str>,
        password: Option<&str>,
        extra: &[(&str, &str)],
    ) -> crate::Result<Vec<(String, String)>> {
        let extra: BTreeMap<String, String> = extra
            .iter()
            .map(|(header, variable)| ((*header).to_string(), (*variable).to_string()))
            .collect();
        ReapiConfig::headers_from_lookup(token, username, password, &extra, |name| match name {
            "USER" => Some("Aladdin".into()),
            "PASS" => Some("open sesame".into()),
            "TOKEN" => Some("t".into()),
            "KEY" => Some("k".into()),
            _ => None,
        })
    }

    #[test]
    fn basic_credentials_become_one_authorization_header() {
        assert_eq!(
            headers(None, Some("USER"), Some("PASS"), &[("x-api-key", "KEY")]).unwrap(),
            vec![
                (
                    "authorization".to_string(),
                    "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==".to_string()
                ),
                ("x-api-key".to_string(), "k".to_string()),
            ]
        );
    }

    #[test]
    fn conflicting_or_partial_credentials_are_rejected() {
        for (token, username, password, extra) in [
            (Some("TOKEN"), Some("USER"), Some("PASS"), &[][..]),
            (None, Some("USER"), None, &[][..]),
            (None, None, Some("PASS"), &[][..]),
            (
                None,
                Some("USER"),
                Some("PASS"),
                &[("Authorization", "KEY")][..],
            ),
            (None, Some("USER"), Some("UNSET"), &[][..]),
        ] {
            assert!(
                headers(token, username, password, extra).is_err(),
                "{token:?} {username:?} {password:?} {extra:?}"
            );
        }
    }
}
