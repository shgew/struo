use std::collections::HashSet;
use std::sync::Arc;

use anyhow::Result;
use rustc_hash::FxHashMap;

pub(super) fn critical_depths(
    reachable: &HashSet<String>,
    dependents: &FxHashMap<String, Vec<Arc<str>>>,
) -> Result<FxHashMap<String, usize>> {
    let mut remaining = FxHashMap::default();
    let mut predecessors: FxHashMap<&str, Vec<&str>> = FxHashMap::default();
    let mut ready = Vec::new();
    for target_id in reachable {
        let mut count = 0;
        if let Some(next_targets) = dependents.get(target_id.as_str()) {
            for next_id in next_targets
                .iter()
                .filter(|next_id| reachable.contains(next_id.as_ref()))
            {
                count += 1;
                predecessors
                    .entry(next_id.as_ref())
                    .or_default()
                    .push(target_id);
            }
        }
        remaining.insert(target_id.as_str(), count);
        if count == 0 {
            ready.push(target_id.as_str());
        }
    }

    let mut depths = FxHashMap::default();
    let mut pending_depths: FxHashMap<&str, usize> = FxHashMap::default();
    while let Some(target_id) = ready.pop() {
        let depth = pending_depths.remove(target_id).unwrap_or(1);
        depths.insert(target_id.to_string(), depth);
        if let Some(previous_targets) = predecessors.get(target_id) {
            for &previous in previous_targets {
                let previous_depth = pending_depths.entry(previous).or_insert(1);
                *previous_depth = (*previous_depth).max(depth.saturating_add(1));
                let count = remaining
                    .get_mut(previous)
                    .expect("predecessor is reachable");
                *count -= 1;
                if *count == 0 {
                    ready.push(previous);
                }
            }
        }
    }
    if depths.len() != reachable.len() {
        let target_id = reachable
            .iter()
            .filter(|target| !depths.contains_key(target.as_str()))
            .min()
            .expect("an unranked target remains");
        anyhow::bail!("cycle detected while ranking graph target `{target_id}`");
    }
    Ok(depths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_depth_prioritizes_the_longest_remaining_chain() {
        let reachable = ["root", "short", "long-a", "long-b"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let dependents = [
            ("short", vec!["root"]),
            ("long-a", vec!["long-b"]),
            ("long-b", vec!["root"]),
        ]
        .into_iter()
        .map(|(id, deps)| (id.to_string(), deps.into_iter().map(Arc::from).collect()))
        .collect();

        let depths = critical_depths(&reachable, &dependents).unwrap();

        assert_eq!(depths["root"], 1);
        assert_eq!(depths["short"], 2);
        assert_eq!(depths["long-b"], 2);
        assert_eq!(depths["long-a"], 3);
    }

    #[test]
    fn critical_depth_rejects_cycles() {
        let reachable = ["a", "b", "leaf"].into_iter().map(str::to_string).collect();
        let dependents = [("a", vec!["b"]), ("b", vec!["a"])]
            .into_iter()
            .map(|(id, deps)| (id.to_string(), deps.into_iter().map(Arc::from).collect()))
            .collect();
        let error = critical_depths(&reachable, &dependents).unwrap_err();
        assert_eq!(
            error.to_string(),
            "cycle detected while ranking graph target `a`"
        );
    }

    #[test]
    fn critical_depth_handles_duplicate_and_unreachable_dependents() {
        let reachable = ["a", "b", "isolated"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let dependents = [("a", vec!["b", "b", "outside"]), ("outside", vec!["a"])]
            .into_iter()
            .map(|(id, deps)| (id.to_string(), deps.into_iter().map(Arc::from).collect()))
            .collect();
        let depths = critical_depths(&reachable, &dependents).unwrap();
        assert_eq!(depths["a"], 2);
        assert_eq!(depths["b"], 1);
        assert_eq!(depths["isolated"], 1);
    }

    #[test]
    fn critical_depth_handles_deep_graphs_without_recursion() {
        let labels: Vec<_> = (0..20_000).map(|index| index.to_string()).collect();
        let reachable = labels.iter().cloned().collect();
        let dependents = labels
            .windows(2)
            .map(|pair| (pair[0].clone(), vec![Arc::from(pair[1].as_str())]))
            .collect();
        let depths = critical_depths(&reachable, &dependents).unwrap();
        for (index, label) in labels.iter().enumerate() {
            assert_eq!(depths[label.as_str()], labels.len() - index);
        }
    }
}
