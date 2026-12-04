use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use struo_cas::{CacheProvider, Digest};

use crate::{Error, Result, WorkspacePath};

const MAX_FILE_BYTES: u64 = 64 * 1024;
const BATCH_SIZE: usize = 64;

type Source = (PathBuf, Metadata);

pub(super) fn eligible(metadata: &Metadata) -> bool {
    metadata.is_file() && metadata.len() <= MAX_FILE_BYTES
}

pub(super) async fn capture(
    cache: &CacheProvider,
    workspace: &Path,
    paths: &[WorkspacePath],
    first: Source,
    remote: bool,
    owner: Option<Arc<dyn Send + Sync>>,
) -> Result<Vec<Digest>> {
    let roots = workspace.to_path_buf();
    let batch = paths[..paths.len().min(BATCH_SIZE)].to_vec();
    let cache = cache.clone();
    tokio::task::spawn_blocking(crate::resource_scope::owned_blocking(move || {
        let _owner = owner;
        let mut first = Some(first);
        let mut bytes = Vec::new();
        let mut digests = Vec::with_capacity(batch.len());
        cache.put_local_blob_batch(|put| {
            for path in &batch {
                let (absolute, metadata) = if let Some(first) = first.take() {
                    first
                } else {
                    let absolute = path.resolve(&roots);
                    let metadata = std::fs::metadata(&absolute)
                        .map_err(|source| super::output_metadata_error(path, source))?;
                    if !eligible(&metadata) {
                        break;
                    }
                    (absolute, metadata)
                };
                read(&absolute, &metadata, remote, &mut bytes).map_err(|source| {
                    Error::ReadOutput {
                        path: path.as_str().to_string(),
                        source,
                    }
                })?;
                digests.push(put(&bytes)?);
            }
            Ok(digests)
        })
    }))
    .await
    .map_err(|source| Error::ReadOutput {
        path: paths[0].as_str().to_string(),
        source: io::Error::other(source),
    })?
}

fn read(absolute: &Path, metadata: &Metadata, remote: bool, bytes: &mut Vec<u8>) -> io::Result<()> {
    #[cfg(test)]
    super::producer_tests::before_capture(absolute);
    bytes.clear();
    if remote {
        bytes.extend_from_slice(super::REMOTE_OUTPUT_MAGIC);
    }
    bytes.extend(crate::file_blob::file_blob_header(metadata));
    let header = bytes.len();
    let size = usize::try_from(metadata.len()).expect("small output size fits in usize");
    File::open(absolute)?
        .take(metadata.len() + 1)
        .read_to_end(bytes)?;
    if bytes.len() - header != size {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file size changed during output capture",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_file_is_rejected_without_buffering_the_new_size() {
        use std::io::Write;

        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"original").unwrap();
        let metadata = file.as_file().metadata().unwrap();
        file.write_all(&vec![0; 128 * 1024]).unwrap();
        let mut bytes = Vec::new();
        assert_eq!(
            read(file.path(), &metadata, false, &mut bytes)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            bytes.len(),
            crate::file_blob::file_blob_header(&metadata).len() + 9
        );
    }
}
