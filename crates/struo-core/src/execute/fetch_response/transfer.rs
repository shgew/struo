use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::sync::Arc;

use futures::StreamExt as _;

use super::{append, check_size, failed, verify, IntegrityHasher, StagedResponse};
use crate::{Error, ExecutionPermit, Integrity, RemoteIoLimits, Result};

pub(super) const MAX_HEADER_BYTES: usize = 64 * 1024;

pub(super) fn validate_headers(
    request: &BTreeMap<String, String>,
    retained: &[String],
) -> Result<()> {
    if request.len() > 128 || retained.len() > 128 {
        return Err(failed("HTTP header count exceeds 128"));
    }
    let mut bytes = 0;
    for name in request.keys().chain(retained) {
        let parsed = reqwest::header::HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| failed("invalid HTTP header name"))?;
        if parsed.as_str() != name || name.len() > 256 {
            return Err(failed(
                "HTTP header names must be lowercase and at most 256 bytes",
            ));
        }
        if matches!(
            name.as_str(),
            "authorization"
                | "proxy-authorization"
                | "cookie"
                | "set-cookie"
                | "x-api-key"
                | "api-key"
        ) {
            return Err(failed(
                "credential headers must not be declared or retained",
            ));
        }
        bytes += name.len();
    }
    if retained.windows(2).any(|names| names[0] >= names[1]) {
        return Err(failed(
            "retained HTTP header names must be sorted and unique",
        ));
    }
    for (name, value) in request {
        if matches!(
            name.as_str(),
            "host"
                | "connection"
                | "transfer-encoding"
                | "content-length"
                | "upgrade"
                | "te"
                | "trailer"
                | "keep-alive"
                | "proxy-connection"
        ) {
            return Err(failed(
                "HTTP routing and transport headers cannot be overridden",
            ));
        }
        reqwest::header::HeaderValue::from_str(value)
            .map_err(|_| failed("invalid HTTP request header value"))?;
        bytes += value.len();
    }
    if bytes > MAX_HEADER_BYTES {
        return Err(failed("HTTP header declaration exceeds 64 KiB"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn http(
    url: reqwest::Url,
    staged: Arc<StagedResponse>,
    bound: u64,
    allow_not_found: bool,
    integrity: Option<&Integrity>,
    authorization_env: Option<&str>,
    request_headers: &BTreeMap<String, String>,
    response_headers: &[String],
    limits: RemoteIoLimits,
    lease: Option<&ExecutionPermit>,
) -> Result<(bool, BTreeMap<String, Vec<String>>)> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .referer(false)
        .build()
        .map_err(|_| failed("creating HTTP client failed"))?;
    let mut request = client.get(url);
    for (name, value) in request_headers {
        request = request.header(name, value);
    }
    if let Some(name) = authorization_env {
        let value = std::env::var(name)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| failed("authorization_env is unset or empty"))?;
        let mut header = reqwest::header::HeaderValue::from_str(&value)
            .map_err(|_| failed("authorization_env contains an invalid header"))?;
        header.set_sensitive(true);
        request = request.header(reqwest::header::AUTHORIZATION, header);
    }
    let response = tokio::time::timeout(limits.stall_timeout, request.send())
        .await
        .map_err(|_| stalled(limits))?
        .map_err(|_| failed("HTTP transport failed"))?;
    let status = response.status().as_u16();
    let mut headers = BTreeMap::new();
    let mut header_bytes = 0;
    let mut header_count = 0;
    for name in response_headers {
        let mut values = Vec::new();
        for value in response.headers().get_all(name) {
            header_bytes += name.len() + value.as_bytes().len();
            header_count += 1;
            if header_bytes > MAX_HEADER_BYTES || header_count > 128 {
                return Err(failed("retained HTTP headers exceed 64 KiB or 128 values"));
            }
            values.push(
                value
                    .to_str()
                    .map_err(|_| failed("retained HTTP header is not text"))?
                    .to_owned(),
            );
        }
        if !values.is_empty() {
            headers.insert(name.clone(), values);
        }
    }
    if status == 404 && allow_not_found {
        return Ok((false, headers));
    }
    if status != 200 {
        return Err(failed(format!("HTTP status {status}")));
    }
    let declared = response.content_length();
    check_size(declared.unwrap_or(0), bound)?;
    let mut stream = response.bytes_stream();
    let mut size = 0_u64;
    let mut hasher = integrity.map(|pin| IntegrityHasher::new(pin.algorithm));
    while let Some(chunk) = tokio::time::timeout(limits.stall_timeout, stream.next())
        .await
        .map_err(|_| stalled(limits))?
    {
        let chunk = chunk.map_err(|_| failed("reading HTTP response failed"))?;
        size = size
            .checked_add(chunk.len() as u64)
            .ok_or_else(|| failed("response size overflow"))?;
        check_size(size, bound)?;
        if declared.is_some_and(|length| size > length) {
            return Err(failed("response exceeds its declared length"));
        }
        if let Some(hasher) = &mut hasher {
            hasher.update(&chunk);
        }
        append(Arc::clone(&staged), chunk, lease).await?;
    }
    if declared.is_some_and(|length| length != size) {
        return Err(failed("response does not match its declared length"));
    }
    verify(hasher, integrity)?;
    Ok((true, headers))
}

pub(super) async fn file(
    path: PathBuf,
    staged: Arc<StagedResponse>,
    bound: u64,
    allow_not_found: bool,
    integrity: Option<&Integrity>,
    deadline: tokio::time::Instant,
    lease: Option<&ExecutionPermit>,
) -> Result<bool> {
    let integrity = integrity.cloned();
    super::super::spawn_admitted(lease, move || {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.custom_flags(libc::O_NONBLOCK);
        }
        let mut source = match options.open(path) {
            Ok(source) => source,
            Err(error) if allow_not_found && error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(false)
            }
            Err(_) => return Err(failed("opening source file failed")),
        };
        let metadata = source
            .metadata()
            .map_err(|_| failed("reading source metadata failed"))?;
        if !metadata.is_file() {
            return Err(failed("source must be a regular file"));
        }
        check_size(metadata.len(), bound)?;
        let mut buffer = vec![0_u8; 64 * 1024];
        let mut size = 0_u64;
        let mut hasher = integrity
            .as_ref()
            .map(|pin| IntegrityHasher::new(pin.algorithm));
        loop {
            if tokio::time::Instant::now() >= deadline {
                return Err(failed("source file transfer deadline exceeded"));
            }
            let length = source
                .read(&mut buffer)
                .map_err(|_| failed("reading source file failed"))?;
            if length == 0 {
                break;
            }
            size = size
                .checked_add(length as u64)
                .ok_or_else(|| failed("response size overflow"))?;
            check_size(size, bound)?;
            if let Some(hasher) = &mut hasher {
                hasher.update(&buffer[..length]);
            }
            (&staged.body)
                .write_all(&buffer[..length])
                .map_err(|_| failed("writing response body failed"))?;
        }
        verify(hasher, integrity.as_ref())?;
        Ok(true)
    })
    .await
    .map_err(|_| failed("source file transfer task failed"))?
}

fn stalled(limits: RemoteIoLimits) -> Error {
    Error::ExecutorStalled {
        executor: crate::Executor::Local.name().to_string(),
        phase: "fetch_response",
        timeout: limits.stall_timeout,
    }
}
