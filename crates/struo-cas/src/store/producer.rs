use super::{stream, Cas};
use crate::{Digest, Result};

impl Cas {
    #[cfg(test)]
    pub(crate) async fn put_produced<W, G>(&self, guard: G, produce: W) -> Result<Digest>
    where
        W: FnOnce(&mut dyn std::io::Write) -> std::io::Result<()> + Send + 'static,
        G: Send + 'static,
    {
        self.put_produced_sized(guard, None, produce).await
    }

    #[cfg(test)]
    pub(crate) async fn put_produced_pipelined<W, G>(&self, guard: G, produce: W) -> Result<Digest>
    where
        W: FnOnce(&mut dyn std::io::Write) -> std::io::Result<()> + Send + 'static,
        G: Send + 'static,
    {
        self.put_produced_pipelined_sized(guard, None, produce)
            .await
    }

    pub(crate) async fn put_produced_sized<W, G>(
        &self,
        guard: G,
        expected: Option<u64>,
        produce: W,
    ) -> Result<Digest>
    where
        W: FnOnce(&mut dyn std::io::Write) -> std::io::Result<()> + Send + 'static,
        G: Send + 'static,
    {
        stream::produce(self, guard, produce, stream::Mode::Inline, expected).await
    }

    pub(crate) async fn put_produced_pipelined_sized<W, G>(
        &self,
        guard: G,
        expected: Option<u64>,
        produce: W,
    ) -> Result<Digest>
    where
        W: FnOnce(&mut dyn std::io::Write) -> std::io::Result<()> + Send + 'static,
        G: Send + 'static,
    {
        stream::produce(self, guard, produce, stream::Mode::Pipelined, expected).await
    }

    pub(crate) async fn put_produced_raw_sized<W, G>(
        &self,
        guard: G,
        expected: Option<u64>,
        produce: W,
    ) -> Result<Digest>
    where
        W: FnOnce(&mut dyn std::io::Write) -> std::io::Result<()> + Send + 'static,
        G: Send + 'static,
    {
        stream::produce(self, guard, produce, stream::Mode::Raw, expected).await
    }

    pub(crate) async fn put_prefixed_file_raw_sized<G>(
        &self,
        guard: G,
        source: std::path::PathBuf,
        header: Vec<u8>,
        expected_file_len: u64,
    ) -> Result<Digest>
    where
        G: Send + 'static,
    {
        stream::produce_prefixed_file_raw(self, source, header, expected_file_len, guard).await
    }

    pub(crate) async fn put_prefixed_file_fast_sized<G>(
        &self,
        guard: G,
        source: std::path::PathBuf,
        header: Vec<u8>,
        expected_file_len: u64,
        workers: u32,
    ) -> Result<Digest>
    where
        G: Send + 'static,
    {
        stream::produce_prefixed_file_fast(self, source, header, expected_file_len, workers, guard)
            .await
    }

    pub(crate) async fn put_produced_parallel_sized<W, G>(
        &self,
        guard: G,
        expected: u64,
        workers: u32,
        produce: W,
    ) -> Result<Digest>
    where
        W: FnOnce(&mut dyn std::io::Write) -> std::io::Result<()> + Send + 'static,
        G: Send + 'static,
    {
        stream::produce(
            self,
            guard,
            produce,
            stream::Mode::Parallel(workers),
            Some(expected),
        )
        .await
    }
}

#[cfg(test)]
#[path = "producer_tests.rs"]
mod tests;
