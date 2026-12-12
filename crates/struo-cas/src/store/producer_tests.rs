use super::*;
use crate::blob::ZSTD_BLOB_MAGIC;
use std::io;
use std::sync::Arc;
use std::time::Duration;

#[tokio::test]
async fn parallel_compression_preserves_order_and_rejects_incomplete_production() {
    let temp = tempfile::tempdir().unwrap();
    let cas = Cas::open(temp.path());
    let provider = crate::CacheProvider::Local(cas.clone());
    let permits = Arc::new(tokio::sync::Semaphore::new(4));
    let mut payload = ZSTD_BLOB_MAGIC.to_vec();
    for i in 0..13_u8 {
        payload.extend(std::iter::repeat_n(i, 813_973));
    }
    let digest = Digest::of_bytes(&payload);
    let len = payload.len() as u64;
    for (fail_at_eof, expected) in [(true, len), (false, len + 1), (false, len)] {
        let bytes = payload.clone();
        let guard = permits.clone().acquire_many_owned(4).await.unwrap();
        let result = provider
            .put_produced_parallel_sized_with_extra(guard, expected, true, move |out| {
                out.write_all(&bytes)?;
                if fail_at_eof {
                    return Err(io::Error::other("producer failed at EOF"));
                }
                Ok(())
            })
            .await;
        if fail_at_eof || expected != len {
            assert!(result.is_err());
            assert!(!cas.has_blob(&digest).await.unwrap());
        } else {
            assert_eq!(result.unwrap(), digest);
            assert_eq!(cas.get_blob(&digest).await.unwrap(), payload);
        }
        assert_eq!(permits.available_permits(), 4);
        assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn produced_raw_compressed_magic_and_empty_blobs_match_streamed_identity() {
    let temp = tempfile::tempdir().unwrap();
    let cas = Cas::open(temp.path());
    let mut random = vec![0; 1024 * 1024 + 17];
    let mut state = 0x1234_5678_u64;
    for byte in &mut random {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = state.to_le_bytes()[0];
    }
    let mut magic = ZSTD_BLOB_MAGIC.to_vec();
    magic.extend_from_slice(&random);
    let parallel_root = tempfile::tempdir().unwrap();
    let parallel = Cas::open(parallel_root.path());
    for (bytes, encoded) in [
        (vec![], false),
        (vec![b'x'; 1024 * 1024 + 1], true),
        (random, false),
        (magic, true),
    ] {
        let expected = Digest::of_bytes(&bytes);
        let produced = bytes.clone();
        let digest = cas
            .put_produced((), move |writer| {
                for chunk in produced.chunks(8191) {
                    writer.write_all(chunk)?;
                }
                Ok(())
            })
            .await
            .unwrap();
        assert_eq!(digest, expected);
        assert_eq!(cas.get_blob(&digest).await.unwrap(), bytes);
        let produced = bytes.clone();
        let length = bytes.len() as u64;
        let parallel_digest = parallel
            .put_produced_pipelined_sized((), Some(length), move |writer| {
                writer.write_all(&produced)
            })
            .await
            .unwrap();
        assert_eq!(parallel_digest, expected);
        assert_eq!(parallel.get_blob(&parallel_digest).await.unwrap(), bytes);
        let stored = std::fs::read(parallel.blob_path(&parallel_digest)).unwrap();
        assert_eq!(stored.starts_with(ZSTD_BLOB_MAGIC), encoded);
        if encoded {
            let header = ZSTD_BLOB_MAGIC.len();
            assert_eq!(&stored[header..header + 8], &length.to_le_bytes());
        }
        assert_eq!(cas.put_stream(bytes.as_slice()).await.unwrap(), digest);
        assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn pipelined_producers_hash_large_writes_and_reject_partial_failures() {
    let temp = tempfile::tempdir().unwrap();
    let cas = Cas::open(temp.path());
    let resources = Arc::new(tokio::sync::Semaphore::new(2));
    let mut magic = ZSTD_BLOB_MAGIC.to_vec();
    magic.extend(vec![31; 3 * 512 * 1024 + 9]);
    for bytes in [vec![], vec![17; 3 * 512 * 1024 + 7], magic] {
        let expected = Digest::of_bytes(&bytes);
        let produced = bytes.clone();
        let guard = Arc::clone(&resources).acquire_many_owned(2).await.unwrap();
        let digest = cas
            .put_produced_pipelined(guard, move |writer| writer.write_all(&produced))
            .await
            .unwrap();
        assert_eq!(digest, expected);
        assert_eq!(cas.get_blob(&digest).await.unwrap(), bytes);
    }
    let bytes = vec![13; 2 * 512 * 1024 + 1];
    let digest = Digest::of_bytes(&bytes);
    let guard = Arc::clone(&resources).acquire_many_owned(2).await.unwrap();
    let error = cas
        .put_produced_pipelined(guard, move |writer| {
            writer.write_all(&bytes)?;
            Err(io::Error::other("producer stopped"))
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("producer stopped"));
    assert!(!cas.has_blob(&digest).await.unwrap());
    assert_eq!(resources.available_permits(), 2);
    assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);
}

struct DropGate {
    _permit: tokio::sync::OwnedSemaphorePermit,
    entered: Option<tokio::sync::oneshot::Sender<()>>,
    release: std::sync::mpsc::Receiver<()>,
}

impl Drop for DropGate {
    fn drop(&mut self) {
        let _ = self.entered.take().unwrap().send(());
        let _ = self.release.recv_timeout(Duration::from_secs(5));
    }
}

#[tokio::test]
async fn successful_publication_retains_guard_until_worker_drop_finishes() {
    let temp = tempfile::tempdir().unwrap();
    let cas = Cas::open(temp.path());
    let resources = Arc::new(tokio::sync::Semaphore::new(2));
    let permit = Arc::clone(&resources).acquire_many_owned(2).await.unwrap();
    let (entered, dropping) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let guard = DropGate {
        _permit: permit,
        entered: Some(entered),
        release: wait,
    };
    let cache = cas.clone();
    let task = tokio::spawn(async move {
        cache
            .put_produced_pipelined(guard, |writer| writer.write_all(b"durable payload"))
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), dropping)
        .await
        .unwrap()
        .unwrap();
    let digest = Digest::of_bytes(b"durable payload");
    assert_eq!(cas.get_blob(&digest).await.unwrap(), b"durable payload");
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(resources.try_acquire().is_err());
    assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);
    release.send(()).unwrap();
    let permit = tokio::time::timeout(Duration::from_secs(5), resources.acquire_many(2))
        .await
        .unwrap()
        .unwrap();
    drop(permit);
}

#[tokio::test]
async fn producer_failure_never_publishes_partial_content() {
    let temp = tempfile::tempdir().unwrap();
    let cas = Cas::open(temp.path());
    let payload = vec![7; 512 * 1024];
    let digest = Digest::of_bytes(&payload);
    let error = cas
        .put_produced((), move |writer| {
            writer.write_all(&payload)?;
            Err(io::Error::other("producer failed after writing"))
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("producer failed after writing"));
    assert!(!cas.has_blob(&digest).await.unwrap());
    assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);
}

#[tokio::test]
async fn publication_failure_cleans_scratch_without_replacing_a_blocking_shard_file() {
    let temp = tempfile::tempdir().unwrap();
    let cas = Cas::open(temp.path());
    let bytes = b"complete but not published";
    let digest = Digest::of_bytes(bytes);
    let destination = cas.blob_path(&digest);
    let shard = destination.parent().unwrap();
    std::fs::create_dir_all(shard.parent().unwrap()).unwrap();
    std::fs::write(shard, b"existing file").unwrap();
    let error = cas
        .put_produced_pipelined((), move |writer| writer.write_all(bytes))
        .await
        .unwrap_err();
    assert!(matches!(error, crate::Error::Io { .. }));
    assert_eq!(std::fs::read(shard).unwrap(), b"existing file");
    assert!(destination.metadata().is_err());
    assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);
}

#[tokio::test]
async fn cancelling_after_actual_writes_retains_worker_guard_and_cleans_scratch() {
    for workers in [2, 3, 4] {
        cancel_after_actual_writes(workers).await;
    }
}

async fn cancel_after_actual_writes(workers: u32) {
    let temp = tempfile::tempdir().unwrap();
    let cas = Cas::open(temp.path());
    let resources = Arc::new(tokio::sync::Semaphore::new(workers as usize));
    let guard = Arc::clone(&resources)
        .acquire_many_owned(workers)
        .await
        .unwrap();
    let (started, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let cache = cas.clone();
    let length = 9 * 1024 * 1024;
    let task = tokio::spawn(async move {
        let produce = move |writer: &mut dyn io::Write| {
            writer.write_all(&vec![9; length - 512 * 1024])?;
            started.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            writer.write_all(&vec![9; 512 * 1024])
        };
        if workers >= 3 {
            cache
                .put_produced_parallel_sized(guard, length as u64, workers - 1, produce)
                .await
        } else {
            cache.put_produced_pipelined(guard, produce).await
        }
    });
    tokio::time::timeout(Duration::from_secs(5), ready)
        .await
        .unwrap()
        .unwrap();
    assert!(std::fs::read_dir(cas.scratch_dir()).unwrap().any(|entry| {
        std::fs::File::open(entry.unwrap().path())
            .unwrap()
            .metadata()
            .unwrap()
            .len()
            >= 512 * 1024
    }));
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(resources.try_acquire().is_err());
    assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);
    release.send(()).unwrap();
    let permit = tokio::time::timeout(Duration::from_secs(5), resources.acquire_many(workers))
        .await
        .unwrap()
        .unwrap();
    drop(permit);
    assert_eq!(cas.stats().await.unwrap().blob_count, 0);
}

#[tokio::test]
async fn raw_production_stores_plain_bytes_and_rejects_the_compressed_marker() {
    let temp = tempfile::tempdir().unwrap();
    let cas = Cas::open(temp.path());
    let provider = crate::CacheProvider::Local(cas.clone());
    let payload = vec![7_u8; 2 * 1024 * 1024];
    let bytes = payload.clone();
    let digest = provider
        .put_produced_raw_sized((), Some(payload.len() as u64), move |out| {
            out.write_all(&bytes)
        })
        .await
        .unwrap();
    assert_eq!(digest, Digest::of_bytes(&payload));
    assert_eq!(std::fs::read(cas.blob_path(&digest)).unwrap(), payload);
    assert_eq!(cas.get_blob(&digest).await.unwrap(), payload);

    let mut marked = ZSTD_BLOB_MAGIC.to_vec();
    marked.extend_from_slice(b"would decode as a compressed blob");
    let marked_digest = Digest::of_bytes(&marked);
    assert!(provider
        .put_produced_raw_sized((), None, move |out| out.write_all(&marked))
        .await
        .is_err());
    assert!(!cas.has_blob(&marked_digest).await.unwrap());
    assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);

    let small = b"small inline raw payload".to_vec();
    let small_copy = small.clone();
    let small_digest = provider
        .put_produced_raw_sized((), Some(small.len() as u64), move |out| {
            out.write_all(&small_copy)
        })
        .await
        .unwrap();
    assert_eq!(small_digest, Digest::of_bytes(&small));
    assert_eq!(cas.get_blob(&small_digest).await.unwrap(), small);

    assert!(provider
        .put_produced_raw_sized((), Some(10), |out| out.write_all(b"short"))
        .await
        .is_err());
    assert_eq!(std::fs::read_dir(cas.scratch_dir()).unwrap().count(), 0);
}
