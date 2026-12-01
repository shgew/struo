use std::io::Read;

use serde::de::DeserializeOwned;

use super::super::{
    SourceTransaction, SourceTransactionError, SourceTransactionResult, MAX_RECORD_BYTES,
};

pub(in crate::source_transaction) fn from_slice<T: DeserializeOwned>(
    bytes: &[u8],
) -> SourceTransactionResult<T> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(SourceTransactionError::Invalid(
            "source transaction JSON exceeds 512 KiB".into(),
        ));
    }
    serde_json::from_slice(bytes)
        .map_err(|error| SourceTransactionError::Invalid(error.to_string()))
}

impl SourceTransaction {
    /// Parse JSON after rejecting encoded input larger than 512 KiB.
    /// Structural and semantic collection limits also apply during decoding.
    /// This synchronous helper does not acquire a resource permit; callers own
    /// admission for the input buffer and decoding work.
    pub fn from_json_slice(bytes: &[u8]) -> SourceTransactionResult<Self> {
        from_slice(bytes)
    }

    /// Read at most 512 KiB plus one overflow byte before invoking the decoder.
    /// Unlike direct `serde_json::from_reader`, an oversized or unterminated
    /// first string cannot grow the decoder's scratch buffer without a bound.
    /// This synchronous helper does not acquire a resource permit; call it
    /// within an admitted operation that budgets for reading and decoding.
    pub fn from_json_reader(reader: impl Read) -> SourceTransactionResult<Self> {
        let mut bytes = Vec::with_capacity(MAX_RECORD_BYTES + 1);
        reader
            .take(MAX_RECORD_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        from_slice(&bytes)
    }
}
