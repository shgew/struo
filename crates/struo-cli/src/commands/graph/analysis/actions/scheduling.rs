use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use struo_core::events::profile::{
    ActionProfile, ProfileActionId, ProfileCache, ProfileDependencyKind,
};
use struo_core::{EvidenceCacheState, RunEventBus};
use struo_frontend::analysis::DeclaredAction;

use super::super::scheduler::ProfileRelease;
use super::AvailableInput;

pub(super) struct BatchProfile {
    frontier: Vec<ProfileRelease>,
    frontier_kind: ProfileDependencyKind,
    outputs: BTreeMap<String, ProfileRelease>,
    next_index: usize,
}

impl BatchProfile {
    pub(super) fn new(frontier: Vec<ProfileRelease>) -> Self {
        Self {
            frontier,
            frontier_kind: ProfileDependencyKind::Target,
            outputs: BTreeMap::new(),
            next_index: 0,
        }
    }

    pub(super) fn action(
        &mut self,
        bus: &RunEventBus,
        target: &str,
        capability: &str,
        declared: &DeclaredAction,
    ) -> ActionProfile {
        let index = self.next_index;
        self.next_index += 1;
        ActionProfile::new(
            Some(bus),
            || ProfileActionId::new(target, capability, index),
            declared.identifier.as_deref(),
            action_kind(declared),
        )
        .expect("batch profiling requires a profile sink")
    }

    pub(super) fn dependencies<'a>(
        &'a self,
        profile: &ActionProfile,
        declared: &DeclaredAction,
        available: &BTreeMap<String, AvailableInput>,
        artifacts: Option<&BTreeMap<String, u32>>,
    ) {
        let mut producers = HashSet::new();
        let mut observe = |release: &'a ProfileRelease, kind| {
            if producers.insert(release.producer.as_ref()) {
                release.observe(profile, kind);
            }
        };
        for input in &declared.inputs {
            if artifacts.is_some_and(|paths| paths.contains_key(input)) {
                continue;
            }
            if let Some((path, value)) =
                super::lowering::enclosing_available_output(available, input)
            {
                if value.same_target {
                    if let Some(release) = self.outputs.get(path) {
                        observe(release, ProfileDependencyKind::Input);
                    }
                }
            } else {
                for (path, _) in super::lowering::generated_input_children(available, input)
                    .filter(|(_, input)| input.same_target)
                {
                    if let Some(release) = self.outputs.get(path) {
                        observe(release, ProfileDependencyKind::Input);
                    }
                }
            }
        }
        if let Some(artifacts) = artifacts {
            for path in artifacts.keys() {
                if let Some(release) = self.outputs.get(path) {
                    observe(release, ProfileDependencyKind::Input);
                }
            }
        }
        // The entire previous batch is joined, not just its input producers.
        for release in &self.frontier {
            observe(release, self.frontier_kind);
        }
    }

    pub(super) fn start_frontier(&mut self) {
        self.frontier.clear();
        self.frontier_kind = ProfileDependencyKind::Batch;
    }

    pub(super) fn complete<'a>(
        &mut self,
        profile: &ActionProfile,
        outputs: impl IntoIterator<Item = &'a String>,
        available_at: Instant,
    ) {
        let release = ProfileRelease {
            producer: Arc::new(profile.id().clone()),
            available_at,
        };
        self.frontier.push(release.clone());
        self.outputs.extend(
            outputs
                .into_iter()
                .map(|path| (path.clone(), release.clone())),
        );
    }

    pub(super) fn into_frontier(self) -> Vec<ProfileRelease> {
        self.frontier
    }
}

pub(super) fn cache_status(state: EvidenceCacheState) -> ProfileCache {
    match state {
        EvidenceCacheState::Hit => ProfileCache::Hit,
        EvidenceCacheState::Miss => ProfileCache::Miss,
        EvidenceCacheState::Bypass => ProfileCache::Bypass,
    }
}

fn action_kind(action: &DeclaredAction) -> &'static str {
    use struo_frontend::analysis::DeclaredActionOperation as Operation;
    match action.operation.as_ref() {
        None => "command",
        Some(Operation::ExpandActions { .. }) => "expand_actions",
        Some(Operation::WriteFile { .. }) => "write_file",
        Some(Operation::CopyPath { .. }) => "copy_path",
        Some(Operation::LinkPath { .. }) => "link_path",
        Some(Operation::MaterializeHostFile { .. }) => "materialize_host_file",
        Some(Operation::MaterializeHostTree { .. }) => "materialize_host_tree",
        Some(Operation::PreparePath { .. }) => "prepare_path",
        Some(Operation::WriteTreeDigest { .. }) => "write_tree_digest",
        Some(Operation::MergeTestCoverage { .. }) => "merge_test_coverage",
        Some(Operation::WriteArchive { .. }) => "write_archive",
        Some(Operation::DownloadFile { .. }) => "download_file",
        Some(Operation::ExtractArchive { .. }) => "extract_archive",
        Some(Operation::GitAcquire { .. }) => "git_acquire",
        Some(Operation::FetchResponse { .. }) => "fetch_response",
        Some(Operation::Download { .. }) => "download",
        Some(Operation::ExtractZip { .. }) => "extract_zip",
    }
}

pub(super) fn take_batch(
    first: DeclaredAction,
    pending: &mut VecDeque<DeclaredAction>,
    limit: usize,
) -> Vec<DeclaredAction> {
    let mut batch = vec![first];
    if batch[0].depends_on_prior_actions {
        return batch;
    }
    while batch.len() < limit {
        let Some(next) = pending.front() else { break };
        if next.depends_on_prior_actions || batch.iter().any(|prior| conflicts(prior, next)) {
            break;
        }
        if let Some(next) = pending.pop_front() {
            batch.push(next);
        }
    }
    batch
}

fn overlaps(left: &str, right: &str) -> bool {
    let left = std::path::Path::new(left);
    let right = std::path::Path::new(right);
    left.starts_with(right) || right.starts_with(left)
}

fn writes(action: &DeclaredAction) -> impl Iterator<Item = &str> {
    action
        .outputs
        .iter()
        .chain(&action.clean_paths)
        .chain(action.stdout.iter())
        .chain(action.stderr.iter())
        .map(String::as_str)
        .chain(action.arg_files.iter().map(|file| file.path.as_str()))
}

fn accesses(action: &DeclaredAction) -> impl Iterator<Item = &str> {
    writes(action).chain(action.inputs.iter().map(String::as_str))
}

fn conflicts(left: &DeclaredAction, right: &DeclaredAction) -> bool {
    writes(left).any(|path| accesses(right).any(|other| overlaps(path, other)))
        || writes(right).any(|path| accesses(left).any(|other| overlaps(path, other)))
        || left
            .clean_paths
            .iter()
            .any(|path| right.create_dirs.iter().any(|dir| overlaps(path, dir)))
        || right
            .clean_paths
            .iter()
            .any(|path| left.create_dirs.iter().any(|dir| overlaps(path, dir)))
        || left
            .create_dirs
            .iter()
            .any(|dir| writes(right).any(|path| std::path::Path::new(dir).starts_with(path)))
        || right
            .create_dirs
            .iter()
            .any(|dir| writes(left).any(|path| std::path::Path::new(dir).starts_with(path)))
        || !left.cacheable
        || !right.cacheable
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(inputs: &[&str], outputs: &[&str], ordered: bool) -> DeclaredAction {
        serde_json::from_value(serde_json::json!({
            "inputs": inputs, "outputs": outputs, "depends_on_prior_actions": ordered,
        }))
        .unwrap()
    }

    #[test]
    fn independent_compilations_share_a_bounded_batch() {
        let first = action(&["a.c"], &["a.o"], false);
        let mut queue = VecDeque::from([
            action(&["b.c"], &["b.o"], false),
            action(&["c.c"], &["c.o"], false),
        ]);
        assert_eq!(take_batch(first, &mut queue, 2).len(), 2);
        assert_eq!(queue.len(), 1);
    }

    #[test]
    fn generated_inputs_signing_and_directory_mutations_serialize() {
        for next in [
            action(&["build/module"], &["consumer.o"], false),
            action(&["build/module"], &["build/module"], false),
            action(&[], &["build"], false),
            action(&[], &["other"], true),
        ] {
            let mut queue = VecDeque::from([next]);
            assert_eq!(
                take_batch(action(&[], &["build/module"], false), &mut queue, 4).len(),
                1
            );
        }
    }

    #[test]
    fn directory_creation_does_not_serialize_sibling_outputs() {
        let mut first = action(&[], &["modules/a"], false);
        first.create_dirs = vec!["modules".into()];
        let mut second = action(&[], &["modules/b"], false);
        second.create_dirs = vec!["modules".into()];
        let mut queue = VecDeque::from([second]);
        assert_eq!(take_batch(first, &mut queue, 4).len(), 2);
    }

    #[test]
    fn captured_streams_and_file_directory_conflicts_are_serialized() {
        let mut first = action(&[], &["first"], false);
        first.stdout = Some("shared.log".into());
        let mut second = action(&[], &["second"], false);
        second.stderr = Some("shared.log".into());
        assert_eq!(take_batch(first, &mut VecDeque::from([second]), 4).len(), 1);

        let first = action(&[], &["build/path"], false);
        let mut second = action(&[], &["other"], false);
        second.create_dirs = vec!["build/path/nested".into()];
        assert_eq!(take_batch(first, &mut VecDeque::from([second]), 4).len(), 1);
    }
}
