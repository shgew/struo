use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

use anyhow::{Context, Result};
use struo_cas::Digest;
use struo_frontend::analysis::{DeclaredAction, DeclaredActionOperation, SharedProvider};
use tokio::sync::{mpsc, watch};

use super::{AvailableInput, BuildOutcome};

pub(super) struct EarlyTarget {
    pub target_id: String,
    pub provider: SharedProvider,
    pub available_inputs: BTreeMap<String, AvailableInput>,
}

struct Target {
    provider: SharedProvider,
    available_inputs: BTreeMap<String, AvailableInput>,
    outputs: BTreeMap<String, watch::Sender<Option<AvailableInput>>>,
    completed_outputs: HashSet<String>,
    announced: bool,
}

pub(super) struct Pipeline {
    targets: Mutex<HashMap<String, Target>>,
    events: mpsc::Sender<EarlyTarget>,
    completed_producers: HashSet<String>,
}

impl Pipeline {
    pub fn new(
        capacity: usize,
        completed_producers: HashSet<String>,
    ) -> (Self, mpsc::Receiver<EarlyTarget>) {
        let (events, receiver) = mpsc::channel(capacity.max(1));
        (
            Self {
                targets: Mutex::new(HashMap::new()),
                events,
                completed_producers,
            },
            receiver,
        )
    }

    pub fn register(
        &self,
        id: &str,
        provider: SharedProvider,
        actions: &[DeclaredAction],
        available_inputs: &BTreeMap<String, AvailableInput>,
        workspace_local: bool,
    ) -> Result<()> {
        let completion_paths = provider
            .get("action_completion_outputs")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .collect::<HashSet<_>>();
        if !workspace_local
            && completion_paths.is_empty()
            && !actions
                .iter()
                .any(|action| !action.ready_outputs.is_empty())
        {
            return Ok(());
        }
        if provider
            .get("materialize_before_dependent_analysis")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            anyhow::ensure!(
                !actions
                    .iter()
                    .any(|action| !action.ready_outputs.is_empty()),
                "ready outputs cannot be published before required target materialization"
            );
            return Ok(());
        }
        let deferred = actions.iter().any(|action| {
            matches!(
                action.operation,
                Some(struo_frontend::analysis::DeclaredActionOperation::ExpandActions { .. })
            )
        });
        if deferred && (workspace_local || !completion_paths.is_empty()) {
            return Ok(());
        }
        anyhow::ensure!(
            !deferred,
            "ready-output producers cannot contain deferred action expansion"
        );
        for (index, action) in actions.iter().enumerate().filter(|_| !workspace_local) {
            for ready in &action.ready_outputs {
                anyhow::ensure!(
                    !action.intermediate && action.operation.is_none(),
                    "ready outputs require a non-intermediate command action"
                );
                for (other_index, other) in actions.iter().enumerate() {
                    for path in action_writes(other) {
                        if other_index == index
                            && (path == &ready.path || other.clean_paths.contains(path))
                        {
                            continue;
                        }
                        let path = std::path::Path::new(path);
                        let ready_path = std::path::Path::new(&ready.path);
                        anyhow::ensure!(
                            !path.starts_with(ready_path) && !ready_path.starts_with(path),
                            "ready output `{}` overlaps another action write",
                            ready.path
                        );
                    }
                }
            }
        }
        let completed_outputs = if self.completed_producers.contains(id) {
            completion_outputs(actions, workspace_local, &completion_paths)
        } else {
            HashSet::new()
        };
        let outputs = actions
            .iter()
            .flat_map(|action| &action.outputs)
            .map(|path| (path.clone(), watch::channel(None).0))
            .collect();
        self.targets.lock().unwrap().insert(
            id.to_string(),
            Target {
                provider,
                available_inputs: available_inputs.clone(),
                outputs,
                completed_outputs,
                announced: false,
            },
        );
        Ok(())
    }

    pub fn can_publish_completed(&self, id: &str, path: &str) -> bool {
        self.targets
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|target| target.completed_outputs.contains(path))
    }

    pub async fn ready(&self, id: &str, path: &str, digest: Digest) -> Result<()> {
        self.publish(
            id,
            path,
            AvailableInput {
                blob_digest: digest,
                same_target: false,
                materialized: true,
            },
        )
        .await
    }

    pub async fn action_complete(
        &self,
        id: &str,
        outputs: &BTreeMap<String, Digest>,
        materialized: bool,
    ) -> Result<()> {
        for (path, digest) in outputs {
            if self.can_publish_completed(id, path) {
                self.publish(
                    id,
                    path,
                    AvailableInput {
                        blob_digest: *digest,
                        same_target: false,
                        materialized,
                    },
                )
                .await?;
            }
        }
        Ok(())
    }

    async fn publish(&self, id: &str, path: &str, input: AvailableInput) -> Result<()> {
        let event = {
            let mut targets = self.targets.lock().unwrap();
            let target = targets
                .get_mut(id)
                .context("missing early-output producer")?;
            let output = target.outputs.get(path).context("unknown early output")?;
            output.send_replace(Some(input));
            if target.announced {
                None
            } else {
                target.announced = true;
                let mut available_inputs = std::mem::take(&mut target.available_inputs);
                available_inputs.insert(path.to_string(), input);
                Some(EarlyTarget {
                    target_id: id.to_string(),
                    provider: target.provider.clone(),
                    available_inputs,
                })
            }
        };
        if let Some(event) = event {
            self.events
                .send(event)
                .await
                .context("graph scheduler stopped")?;
        }
        Ok(())
    }

    pub async fn inputs<'a>(
        &self,
        owner: &str,
        paths: impl Iterator<Item = &'a str>,
    ) -> Result<BTreeMap<String, AvailableInput>> {
        let waiting = {
            let targets = self.targets.lock().unwrap();
            paths
                .flat_map(|path| {
                    targets
                        .iter()
                        .filter(|(id, _)| id.as_str() != owner)
                        .flat_map(|(_, target)| &target.outputs)
                        .filter(|(output, _)| {
                            let path = std::path::Path::new(path);
                            let output = std::path::Path::new(output);
                            path.starts_with(output) || output.starts_with(path)
                        })
                        .map(|(output, state)| (output.clone(), state.subscribe()))
                        .collect::<Vec<_>>()
                })
                .collect::<BTreeMap<_, _>>()
        };
        let mut inputs = BTreeMap::new();
        for (path, mut state) in waiting {
            loop {
                if let Some(input) = *state.borrow_and_update() {
                    inputs.insert(path, input);
                    break;
                }
                state
                    .changed()
                    .await
                    .context("output producer disappeared")?;
            }
        }
        Ok(inputs)
    }

    pub fn validate(&self, id: &str, outputs: &BTreeMap<String, Digest>) -> Result<()> {
        let targets = self.targets.lock().unwrap();
        if let Some(target) = targets.get(id) {
            for (path, state) in &target.outputs {
                if let Some(early) = *state.borrow() {
                    if let Some(digest) = outputs.get(path) {
                        anyhow::ensure!(
                            early.blob_digest == *digest,
                            "early output `{path}` changed after readiness"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    pub fn complete(&self, id: &str, outcome: &BuildOutcome, restored: bool) -> Result<()> {
        self.validate(id, &outcome.result.outputs)?;
        let mut targets = self.targets.lock().unwrap();
        if let Some(target) = targets.get_mut(id) {
            target.available_inputs.clear();
            for (path, state) in &target.outputs {
                anyhow::ensure!(
                    state.borrow().is_none() || outcome.result.outputs.contains_key(path),
                    "ready output `{path}` missing at target completion"
                );
                if let Some(input) = outcome.available_inputs.get(path) {
                    let mut input = *input;
                    input.same_target = false;
                    if restored && outcome.outputs.contains(path) {
                        input.materialized = true;
                    }
                    state.send_replace(Some(input));
                }
            }
        }
        Ok(())
    }
}

fn action_writes(action: &DeclaredAction) -> impl Iterator<Item = &String> {
    action
        .outputs
        .iter()
        .chain(&action.clean_paths)
        .chain(action.stdout.iter())
        .chain(action.stderr.iter())
        .chain(action.arg_files.iter().map(|file| &file.path))
}

fn completion_outputs(
    actions: &[DeclaredAction],
    workspace_local: bool,
    completion_paths: &HashSet<&str>,
) -> HashSet<String> {
    actions
        .iter()
        .enumerate()
        .filter(|(_, action)| {
            !action.intermediate
                && matches!(
                    action.operation,
                    None | Some(DeclaredActionOperation::WriteFile { .. })
                )
        })
        .flat_map(|(index, action)| {
            action.outputs.iter().filter(move |output| {
                let selected = completion_paths.contains(output.as_str())
                    || (workspace_local && action.operation.is_none());
                if !selected {
                    return false;
                }
                let output = std::path::Path::new(output);
                !actions.iter().enumerate().any(|(other_index, other)| {
                    other_index != index
                        && action_writes(other).any(|path| {
                            let path = std::path::Path::new(path);
                            path.starts_with(output) || output.starts_with(path)
                        })
                })
            })
        })
        .cloned()
        .collect()
}
