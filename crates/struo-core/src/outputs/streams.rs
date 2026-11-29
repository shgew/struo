use std::path::Path;

use struo_cas::{ActionResult, CacheProvider};

use crate::{Error, Result};

pub(crate) async fn restore(
    result: &ActionResult,
    workspace: &Path,
    cache: &CacheProvider,
) -> Result<()> {
    if result.outputs.is_empty() {
        return Ok(());
    }
    for relative in result.outputs.keys() {
        if !relative.starts_with(".struo/out/") {
            return Err(Error::RestoreOutput {
                path: relative.clone(),
                source: std::io::Error::other("confined pipe output must be under .struo/out/"),
            });
        }
        super::confinement::validate_parent(workspace, relative)?;
    }
    let staging = std::sync::Arc::new(super::StagingDir::create(workspace)?);
    let outputs = super::prefetch::restore(result, cache, &staging).await?;
    super::commit::run(|| {
        super::with_output_lock(workspace, || {
            for output in outputs {
                super::confinement::validate_parent(workspace, &output.rel)?;
                crate::restore_file::restore(
                    &workspace.join(&output.rel),
                    output.blob.into_reader()?,
                    0o600,
                    None,
                )
                .map_err(|source| Error::RestoreOutput {
                    path: output.rel,
                    source,
                })?;
            }
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[tokio::test]
    async fn pipe_bytes_are_not_interpreted_as_artifact_envelopes() {
        let workspace = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let cache = CacheProvider::open_local(storage.path());
        for bytes in [
            b"struo.file.v1\0\xA4\x01\x00\x00binary\x00\xFF".as_slice(),
            b"struo.directory.v2\0binary\x00\xFF".as_slice(),
            b"struo.directory.a1\0binary\x00\xFF".as_slice(),
            b"struo.remote-output.v1\0binary\x00\xFF".as_slice(),
        ] {
            let result = ActionResult {
                exit_code: 0,
                stdout: None,
                stderr: None,
                outputs: BTreeMap::from([(
                    ".struo/out/stream".to_string(),
                    cache.put_blob(bytes).await.unwrap(),
                )]),
            };
            restore(&result, workspace.path(), &cache).await.unwrap();
            assert_eq!(
                std::fs::read(workspace.path().join(".struo/out/stream")).unwrap(),
                bytes
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn pipe_publication_rejects_symlink_ancestors_without_touching_sources() {
        let workspace = tempfile::tempdir().unwrap();
        let storage = tempfile::tempdir().unwrap();
        let cache = CacheProvider::open_local(storage.path());
        std::fs::create_dir(workspace.path().join(".struo")).unwrap();
        std::fs::create_dir(workspace.path().join("source")).unwrap();
        std::fs::write(workspace.path().join("source/sentinel"), b"original").unwrap();
        std::os::unix::fs::symlink("../source", workspace.path().join(".struo/out")).unwrap();
        let result = ActionResult {
            exit_code: 0,
            stdout: None,
            stderr: None,
            outputs: BTreeMap::from([(
                ".struo/out/sentinel".to_string(),
                cache.put_blob(b"mutation").await.unwrap(),
            )]),
        };
        assert!(restore(&result, workspace.path(), &cache).await.is_err());
        assert_eq!(
            std::fs::read(workspace.path().join("source/sentinel")).unwrap(),
            b"original"
        );
    }
}
