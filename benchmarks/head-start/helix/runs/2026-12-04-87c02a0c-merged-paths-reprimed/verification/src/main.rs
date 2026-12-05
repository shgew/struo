use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;
use rustc_hash::FxHashMap;

type Value = [u8; 34];

fn main() {
    let paths: Vec<Vec<Vec<String>>> = serde_json::from_reader(
        std::fs::File::open(std::env::args().nth(1).unwrap()).unwrap(),
    ).unwrap();
    let sets: Vec<Vec<BTreeMap<String, Value>>> = paths.into_iter().map(|deps| deps.into_iter().enumerate().map(|(i, paths)| paths.into_iter().map(|p| (p, [i as u8;34])).collect()).collect()).collect();
    for owned in [false, true] {
        let mut times = [0.0;2];
        for round in 0..20 {
            for deps in &sets {
                let expected: BTreeMap<_,_> = deps.iter().flat_map(|d| d.iter().map(|(p,v)| (p.clone(),*v))).collect();
                for optimize in if round % 2 == 0 {[false,true]} else {[true,false]} {
                    let copied = if owned { deps.clone() } else { Vec::new() };
                    let start = Instant::now();
                    let mut merged = FxHashMap::default();
                    if owned {
                        for d in copied {
                            if optimize {
                                merged.reserve(d.len().saturating_sub(merged.len()));
                                for (p,v) in d { merged.insert(p,v); }
                            } else { merged.extend(d.into_iter().map(|(p,v)| (p,v))); }
                        }
                    } else {
                        for d in deps {
                            if optimize { merged.reserve(d.len().saturating_sub(merged.len())); }
                            for (p,v) in d {
                                if let Some(old) = merged.get_mut(p) { *old = *v; }
                                else { merged.insert(p.clone(),*v); }
                            }
                        }
                    }
                    let merged: BTreeMap<_,_> = merged.into_iter().collect();
                    black_box(&merged);
                    times[usize::from(optimize)] += start.elapsed().as_secs_f64();
                    assert_eq!(merged, expected);
                }
            }
        }
        println!("owned={owned}: baseline={} optimized={} ratio={}",times[0],times[1],times[1]/times[0]);
    }
}
