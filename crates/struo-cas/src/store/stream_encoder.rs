use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::sync::mpsc::{self, SyncSender};
use std::thread::JoinHandle;

pub(super) const PIPELINE_CHUNK: usize = 512 * 1024;
type Encoder = zstd::stream::write::Encoder<'static, BufWriter<File>>;

#[derive(Clone, Copy)]
pub(in crate::store) enum Mode {
    Inline,
    Pipelined,
    Parallel(u32),
    Raw,
}

pub(super) enum Compression {
    Inline(Encoder),
    Pipelined(Worker),
}

impl Compression {
    pub(super) fn pipelined(mut encoder: Encoder) -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Option<Vec<u8>>>(1);
        let thread = std::thread::Builder::new()
            .name("struo-cas-encode".into())
            .spawn(move || {
                while let Ok(chunk) = receiver.recv() {
                    match chunk {
                        Some(bytes) => encoder.write_all(&bytes)?,
                        None => return finish(encoder),
                    }
                }
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "encoding producer ended without EOF",
                ))
            })?;
        Ok(Self::Pipelined(Worker {
            sender: Some(sender),
            thread: Some(thread),
        }))
    }

    pub(super) fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        match self {
            Self::Inline(encoder) => encoder.write_all(bytes),
            Self::Pipelined(worker) => {
                let sender = worker.sender.as_ref().ok_or_else(stopped)?;
                for chunk in bytes.chunks(PIPELINE_CHUNK) {
                    if sender.send(Some(chunk.to_vec())).is_err() {
                        worker.join()?;
                        return Err(stopped());
                    }
                }
                Ok(())
            }
        }
    }

    pub(super) fn finish(self) -> io::Result<File> {
        match self {
            Self::Inline(encoder) => finish(encoder),
            Self::Pipelined(mut worker) => {
                let sender = worker.sender.take().ok_or_else(stopped)?;
                let _ = sender.send(None);
                drop(sender);
                worker.join()
            }
        }
    }
}

fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "encoder stopped")
}

fn finish(encoder: Encoder) -> io::Result<File> {
    let mut file = encoder.finish()?;
    file.flush()?;
    file.into_inner().map_err(io::IntoInnerError::into_error)
}

pub(super) struct Worker {
    sender: Option<SyncSender<Option<Vec<u8>>>>,
    thread: Option<JoinHandle<io::Result<File>>>,
}

impl Worker {
    fn join(&mut self) -> io::Result<File> {
        drop(self.sender.take());
        self.thread
            .take()
            .unwrap()
            .join()
            .map_err(|_| io::Error::other("encoder panicked"))?
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_explicit_eof_is_not_success() {
        let file = tempfile::tempfile().unwrap();
        let encoder = Encoder::new(BufWriter::new(file), crate::blob::ZSTD_LEVEL).unwrap();
        let mut compression = Compression::pipelined(encoder).unwrap();
        compression.write_all(&[3; 1024]).unwrap();
        let Compression::Pipelined(mut worker) = compression else {
            unreachable!();
        };
        assert_eq!(
            worker.join().unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn preserves_the_sink_error_during_sends_and_at_eof() {
        let scratch = tempfile::NamedTempFile::new().unwrap();
        let read_only = || File::open(scratch.path()).unwrap();
        let expected = read_only().write_all(b"no write access").unwrap_err();
        let pipeline = || {
            let encoder = Encoder::new(BufWriter::with_capacity(0, read_only()), 1).unwrap();
            Compression::pipelined(encoder).unwrap()
        };

        let mut compression = pipeline();
        compression.write_all(b"buffered until EOF").unwrap();
        assert_eq!(
            compression.finish().unwrap_err().raw_os_error(),
            expected.raw_os_error()
        );

        let mut input = vec![0; 4 * PIPELINE_CHUNK];
        let mut state = 0x1234_5678_u64;
        for byte in &mut input {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = state.to_le_bytes()[0];
        }
        let mut compression = pipeline();
        assert_eq!(
            compression.write_all(&input).unwrap_err().raw_os_error(),
            expected.raw_os_error()
        );
        assert_eq!(
            compression.finish().unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
    }
}
