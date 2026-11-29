//! Private-channel framing for the persistent local worker pilot.
//!
//! The supervisor must discard the connection on any I/O or framing error, or
//! if either operation is cancelled. Successful protocol exchange is not an
//! isolation or output-publication guarantee.

use std::io::{self, Write};
use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const VERSION: u32 = 1;
const REQUEST_BYTES: usize = 8 * 1024 * 1024;
const RESPONSE_BYTES: u32 = 256 * 1024;

#[derive(Serialize)]
pub struct Input<'a> {
    pub path: &'a str,
    pub digest: &'a str,
}

#[derive(Serialize)]
pub struct Request<'a> {
    /// Allocated by the supervisor, never reused on the same connection.
    pub request_id: NonZeroU32,
    pub root: &'a str,
    pub cwd: &'a str,
    pub scratch: &'a str,
    pub arguments: &'a [&'a str],
    pub inputs: &'a [Input<'a>],
    pub outputs: &'a [&'a str],
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    version: u32,
    request_id: NonZeroU32,
    pub exit_code: i32,
    pub diagnostics: String,
}

/// Write a length-prefixed UTF-8 JSON request and flush the protocol channel.
/// The prefix is a four-byte unsigned big-endian length.
/// Discard the connection if the write is cancelled or fails.
///
/// # Errors
/// Returns `InvalidInput` without writing if the encoded request is too large,
/// or the channel's I/O error if writing or flushing fails.
pub async fn write_request(
    channel: &mut (impl AsyncWrite + Unpin),
    request: &Request<'_>,
) -> io::Result<()> {
    #[derive(Serialize)]
    struct Frame<'a, 'data> {
        version: u32,
        #[serde(flatten)]
        request: &'a Request<'data>,
    }

    let mut payload = BoundedRequest(Vec::new());
    serde_json::to_writer(
        &mut payload,
        &Frame {
            version: VERSION,
            request,
        },
    )
    .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid worker request frame"))?;
    let size = u32::try_from(payload.0.len()).expect("bounded request length fits in u32");
    channel.write_u32(size).await?;
    channel.write_all(&payload.0).await?;
    channel.flush().await
}

/// Read exactly one response for the outstanding request. The caller owns the
/// deadline. Discard the connection if reading is cancelled or fails.
///
/// # Errors
/// Returns `InvalidData` for a malformed, oversized or misrouted frame, or an
/// I/O error for an interrupted or closed channel.
pub async fn read_response(
    channel: &mut (impl AsyncRead + Unpin),
    request_id: NonZeroU32,
) -> io::Result<Response> {
    let size = channel.read_u32().await?;
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid worker response frame");
    if size == 0 || size > RESPONSE_BYTES {
        return Err(invalid());
    }
    let mut payload = vec![0; size as usize];
    channel.read_exact(&mut payload).await?;
    if payload
        .iter()
        .find(|&&byte| !matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
        != Some(&b'{')
    {
        return Err(invalid());
    }
    let response: Response = serde_json::from_slice(&payload).map_err(|_| invalid())?;
    if response.version != VERSION || response.request_id != request_id {
        return Err(invalid());
    }
    Ok(response)
}

struct BoundedRequest(Vec<u8>);

impl Write for BoundedRequest {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > REQUEST_BYTES - self.0.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker request exceeds frame limit",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
