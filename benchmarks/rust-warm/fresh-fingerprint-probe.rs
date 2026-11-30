use std::{
    fs::File,
    io::{self, Read},
    time::Instant,
};

fn hash(path: &str, block: usize, parallel: bool) -> io::Result<blake3::Hash> {
    let mut file = File::open(path)?;
    let mut h = blake3::Hasher::new();
    h.update(b"struo.file.v1\0\xed\x01\0\0");
    if block == 0 {
        h.update_reader(file)?;
    } else {
        let mut buf = vec![0; block];
        let mut run = || -> io::Result<()> {
            loop {
                match file.read(&mut buf) {
                    Ok(0) => return Ok(()),
                    Ok(n) if parallel => {
                        h.update_rayon(&buf[..n]);
                    }
                    Ok(n) => {
                        h.update(&buf[..n]);
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
        };
        if parallel {
            rayon_core::ThreadPoolBuilder::new()
                .num_threads(2)
                .build_scoped(|thread| thread.run(), |pool| pool.install(run))
                .map_err(io::Error::other)??;
        } else {
            run()?;
        }
    }
    Ok(h.finalize())
}

fn main() -> io::Result<()> {
    let path = std::env::args().nth(1).unwrap();
    let expected = hash(&path, 0, false)?;
    let modes = [
        (0, false),
        (256 * 1024, false),
        (1024 * 1024, false),
        (1024 * 1024, true),
        (2 * 1024 * 1024, true),
    ];
    println!("round\tbytes\tparallel\tns\tdigest");
    for round in 0..26 {
        for j in 0..modes.len() {
            let index = (round / 2
                + if round % 2 == 0 {
                    j
                } else {
                    modes.len() - j - 1
                })
                % modes.len();
            let (bytes, parallel) = modes[index];
            let start = Instant::now();
            let got = hash(&path, bytes, parallel)?;
            let ns = start.elapsed().as_nanos();
            assert_eq!(got, expected);
            if round > 1 {
                println!("{round}\t{bytes}\t{parallel}\t{ns}\t{got}");
            }
        }
    }
    Ok(())
}
