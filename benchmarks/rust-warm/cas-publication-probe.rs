use std::{fs::File, io, path::PathBuf, sync::Arc, time::Instant};

use struo_cas::{CacheProvider, Cas, Digest};
use tokio::sync::Semaphore;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = PathBuf::from(args.next().expect("input file"));
    let root = tempfile::tempdir_in(args.next().expect("scratch parent"))?;
    let cas = Cas::open(root.path());
    let provider = CacheProvider::Local(cas.clone());
    let input_len = std::fs::metadata(&input)?.len();
    let slots = Arc::new(Semaphore::new(2));
    let guard = slots.clone().acquire_many_owned(2).await?;
    let captured = input.clone();
    let start = Instant::now();
    let digest = provider
        .put_produced_pipelined_sized(guard, Some(input_len), move |output| {
            io::copy(&mut File::open(&captured)?, output)?;
            Ok(())
        })
        .await?;
    let elapsed = start.elapsed();

    let expected = std::fs::read(input)?;
    assert_eq!(digest, Digest::of_bytes(&expected));
    assert_eq!(cas.get_blob(&digest).await?, expected);
    assert_eq!(slots.available_permits(), 2);
    println!("{}\t{digest}", elapsed.as_nanos());
    Ok(())
}
