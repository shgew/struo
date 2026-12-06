//! Host commands answered from their declared inputs, and the check that a
//! recorded answer survives a change to the inherited environment.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use super::observation::command_observation_holds;
use super::{cached_host_tree_digest, file_sha256_hex, inherited_environment_sha256, sha256_hex};
use crate::analysis::store::{
    executable_access, AnalysisObservations, CommandPolicy, HostCache, Observation,
    HOST_COMMAND_OUTPUT_LIMIT,
};

pub(in crate::analysis) struct CachedCommand<'a> {
    /// Command line as the caller wrote it, which names the cache slot.
    pub argv: &'a [String],
    /// Executable the first argument resolved to.
    pub program: &'a str,
    pub inputs: &'a [String],
    pub env: &'a BTreeMap<String, String>,
    pub files: &'a BTreeMap<String, String>,
    pub cwd: &'a Path,
    pub merge_stderr: bool,
    pub check: bool,
    pub identity: Option<&'a str>,
}

pub(in crate::analysis) struct Answer {
    pub output: String,
    pub success: bool,
    /// Content of the executable and of each declared input when answered.
    pub inputs: Vec<Observation>,
    pub environment_sha256: String,
}

impl CachedCommand<'_> {
    /// Answer from the workspace metadata cache, running the command when its
    /// inputs changed or it was never asked under the current environment.
    pub(in crate::analysis) fn answer(
        &self,
        host_cache: &HostCache,
        workspace_root: &Path,
    ) -> Result<Answer> {
        let environment = inherited_environment_sha256();
        let mut inputs = Vec::new();
        for path in std::iter::once(self.program).chain(self.inputs.iter().map(String::as_str)) {
            anyhow::ensure!(
                Path::new(path).is_absolute(),
                "host_cached_command inputs must be absolute file or directory paths"
            );
            host_cache.observe_path(Path::new(path));
            inputs.push(if Path::new(path).is_dir() {
                Observation::TreeDigest {
                    path: path.to_owned(),
                    sha256: cached_host_tree_digest(host_cache, workspace_root, Path::new(path))?,
                }
            } else {
                Observation::FileDigest {
                    path: path.to_owned(),
                    sha256: file_sha256_hex(Path::new(path))?,
                }
            });
        }
        let slot = sha256_hex(&serde_json::to_vec(&(
            self.argv,
            self.env,
            self.cwd,
            self.merge_stderr,
            self.check,
        ))?);
        let key = sha256_hex(&serde_json::to_vec(&(
            "validated-inputs-v4",
            &inputs,
            self.identity,
            self.files,
        ))?);
        let (output, success) =
            crate::analysis::metadata::command(workspace_root, &slot, &key, &environment, || {
                self.run(host_cache, &inputs, &environment)
            })?;
        Ok(Answer {
            output,
            success,
            inputs,
            environment_sha256: environment,
        })
    }

    fn run(
        &self,
        host_cache: &HostCache,
        inputs: &[Observation],
        environment: &str,
    ) -> Result<(String, bool)> {
        let stamps = inputs
            .iter()
            .map(|input| -> Result<_> {
                let stamp = crate::analysis::metadata::input_stamp(Path::new(input_path(input)))?;
                validate_input(input)?;
                Ok(stamp)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut argv = self.argv.to_vec();
        if let Some(program) = argv.first_mut() {
            self.program.clone_into(program);
        }
        let output = super::command_files::with_files(self.files, &argv, self.env, |argv, env| {
            host_cache.run_command(
                argv,
                env,
                Some(self.cwd),
                self.merge_stderr,
                self.check,
                HOST_COMMAND_OUTPUT_LIMIT,
            )
        })?;
        for (input, stamp) in inputs.iter().zip(stamps) {
            anyhow::ensure!(
                crate::analysis::metadata::input_stamp(Path::new(input_path(input)))? == stamp,
                "host_cached_command input changed during execution"
            );
            validate_input(input)?;
        }
        anyhow::ensure!(
            inherited_environment_sha256() == environment
                && executable_access(Path::new(self.program)),
            "host_cached_command execution environment changed"
        );
        Ok(output)
    }
}

fn input_path(input: &Observation) -> &str {
    match input {
        Observation::FileDigest { path, .. } | Observation::TreeDigest { path, .. } => path,
        _ => unreachable!("cached command inputs are file or tree digests"),
    }
}

fn validate_input(input: &Observation) -> Result<()> {
    let (actual, expected) = match input {
        Observation::FileDigest { path, sha256 } => (file_sha256_hex(Path::new(path))?, sha256),
        Observation::TreeDigest { path, sha256 } => (
            struo_host_tree::host_tree_sha256_hex(Path::new(path))?,
            sha256,
        ),
        _ => unreachable!("cached command inputs are file or tree digests"),
    };
    anyhow::ensure!(
        actual == *expected,
        "host_cached_command input changed during execution"
    );
    Ok(())
}

/// Whether a recorded cached command still gives its answer.
///
/// While the inherited environment is the one the answer was given under,
/// the record holds with its inputs, which the ledger checks beside it. Under
/// any other environment the command is asked again, because no declaration
/// can say which variables it reads, and the record holds if the answer is
/// the same. The metadata cache remembers each environment it was asked
/// under, so a given environment costs one run.
pub(in crate::analysis) fn holds(
    host_cache: &HostCache,
    workspace_root: &Path,
    observation: &Observation,
) -> bool {
    let Observation::CachedCommand {
        argv,
        program,
        inputs,
        env,
        files,
        cwd,
        merge_stderr,
        check,
        identity,
        output_sha256,
        environment_sha256,
    } = observation
    else {
        return false;
    };
    if inherited_environment_sha256() == *environment_sha256 {
        return true;
    }
    let Ok(memo) = serde_json::to_vec(observation).map(|bytes| sha256_hex(&bytes)) else {
        return false;
    };
    host_cache.cached_command_holds(memo, || {
        let command = CachedCommand {
            argv,
            program,
            inputs,
            env,
            files,
            cwd: Path::new(cwd),
            merge_stderr: *merge_stderr,
            check: *check,
            identity: identity.as_deref(),
        };
        let holds = cfg!(unix)
            && executable_access(Path::new(program))
            && command
                .answer(host_cache, workspace_root)
                .is_ok_and(|answer| {
                    answer.success && sha256_hex(answer.output.as_bytes()) == *output_sha256
                });
        tracing::debug!(
            holds,
            "checked a cached host command under a changed environment"
        );
        holds
    })
}

/// Whether every host command in `observations` still gives its recorded
/// answer, for a caller that holds a ledger outside an analysis session and
/// finds the inherited environment is not one the answers were given under.
///
/// Commands are independent, so they are asked at once, bounded by the
/// host's parallelism.
#[must_use]
pub fn recorded_commands_hold(workspace_root: &Path, observations: &AnalysisObservations) -> bool {
    let commands = observations
        .entries()
        .iter()
        .filter(|observation| is_command(observation))
        .collect::<Vec<_>>();
    let host_cache = HostCache::default();
    let parallelism = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    commands.chunks(parallelism).all(|chunk| {
        std::thread::scope(|scope| {
            let checks = chunk
                .iter()
                .map(|observation| {
                    let host_cache = &host_cache;
                    scope.spawn(move || match observation {
                        Observation::CachedCommand { .. } => {
                            holds(host_cache, workspace_root, observation)
                        }
                        _ => {
                            command_observation_holds(host_cache, observation, CommandPolicy::Rerun)
                        }
                    })
                })
                .collect::<Vec<_>>();
            // The scope joins whichever checks this leaves unread.
            checks
                .into_iter()
                .all(|check| check.join().unwrap_or(false))
        })
    })
}

/// Whether `observation` is the recorded answer of a host command.
#[must_use]
pub fn is_command(observation: &Observation) -> bool {
    matches!(
        observation,
        Observation::Command { .. } | Observation::CachedCommand { .. }
    )
}
