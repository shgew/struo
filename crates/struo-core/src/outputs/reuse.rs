use std::io::Write;
use std::path::Path;

use struo_cas::{CacheProvider, Digest};

use crate::{Error, Result};

pub(super) async fn file(
    path: &Path,
    metadata: &std::fs::Metadata,
    cache: &CacheProvider,
    remote: bool,
    owner: Option<std::sync::Arc<dyn Send + Sync>>,
) -> Result<Option<Digest>> {
    if !metadata.is_file() {
        return Ok(None);
    }
    let source = path.to_path_buf();
    let metadata = metadata.clone();
    let digest = tokio::task::spawn_blocking(crate::resource_scope::owned_blocking(move || {
        let _owner = owner;
        #[cfg(test)]
        super::producer_tests::before_capture(&source);
        let mut writer = crate::digest_writer::DigestWriter::default();
        if remote {
            writer.write_all(super::REMOTE_OUTPUT_MAGIC)?;
        }
        crate::file_blob::write_file_blob(&source, &metadata, &mut writer)?;
        Ok::<_, std::io::Error>(writer.finish())
    }))
    .await
    .map_err(|error| Error::ReadOutput {
        path: path.display().to_string(),
        source: std::io::Error::other(error),
    })?
    .map_err(|source| Error::ReadOutput {
        path: path.display().to_string(),
        source,
    })?;
    Ok(cache.reuse_local_blob(&digest).await?.then_some(digest))
}
