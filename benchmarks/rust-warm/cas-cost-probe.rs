use std::{
    fs::File,
    io::{self, BufWriter, Read, Write},
    time::Instant,
};

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let mut input = File::open(&args[1])?;
    let mode = &args[2];
    let mut raw = mode
        .contains('r')
        .then(|| File::create(&args[3]).map(BufWriter::new))
        .transpose()?;
    let mut encoded = mode
        .contains('z')
        .then(|| {
            zstd::Encoder::new(
                BufWriter::with_capacity(512 * 1024, File::create(&args[4])?),
                args[5].parse().unwrap(),
            )
        })
        .transpose()?;
    let mut hash = blake3::Hasher::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let start = Instant::now();
    let encoded_size = if mode.contains('p') {
        let (send, receive) = std::sync::mpsc::sync_channel::<Vec<u8>>(1);
        std::thread::scope(|scope| {
            let worker = scope.spawn(move || {
                let mut encoder = encoded.take().unwrap();
                for data in receive {
                    encoder.write_all(&data)?;
                }
                finish(encoder)
            });
            let copied = (|| {
                loop {
                    let n = input.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    let data = &buffer[..n];
                    hash.update(data);
                    raw.as_mut().unwrap().write_all(data)?;
                    send.send(data.to_vec()).map_err(io::Error::other)?;
                }
                raw.as_mut().unwrap().flush()
            })();
            drop(send);
            let result = worker.join().unwrap();
            copied?;
            result
        })?
    } else {
        loop {
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            let data = &buffer[..n];
            hash.update(data);
            if let Some(raw) = &mut raw {
                raw.write_all(data)?;
            }
            if let Some(encoded) = &mut encoded {
                encoded.write_all(data)?;
            }
        }
        if let Some(raw) = &mut raw {
            raw.flush()?;
        }
        if let Some(writer) = encoded {
            finish(writer)?
        } else {
            0
        }
    };
    println!(
        "{mode}\t{}\t{}\t{encoded_size}\t{}",
        args[5],
        start.elapsed().as_nanos(),
        hash.finalize()
    );
    Ok(())
}

fn finish(writer: zstd::Encoder<'_, BufWriter<File>>) -> io::Result<u64> {
    let mut encoded = writer.finish()?;
    encoded.flush()?;
    Ok(encoded.get_ref().metadata()?.len())
}
