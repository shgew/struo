use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use crate::{Diagnostic, GraphTarget};

/// Report every source pattern of `graph` that matches no file, except the
/// ones `awaited` accepts.
///
/// Targets of one package often name the same pattern, so each distinct
/// pattern is asked of the filesystem once, and the distinct ones are asked
/// side by side within the command's CPU limit.
pub(super) fn validate_sources(
    workspace: &Path,
    graph: &[&GraphTarget],
    awaited: &dyn Fn(&str) -> bool,
    changed_paths: Option<&BTreeSet<String>>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut questions = Vec::new();
    let mut asked = HashMap::new();
    let mut uses = Vec::new();
    for target in graph {
        for source in &target.srcs {
            if awaited(source) {
                continue;
            }
            let package = if source.starts_with(".struo/") {
                ""
            } else {
                target.label.package.as_str()
            };
            if let Some(changed) = changed_paths {
                if !pattern_affected_by(package, source, changed) {
                    continue;
                }
            }
            let question = *asked.entry((package, source.as_str())).or_insert_with(|| {
                questions.push((package, source.as_str()));
                questions.len() - 1
            });
            uses.push((*target, source.as_str(), question));
        }
    }
    if questions.is_empty() {
        return;
    }
    let answers = answer(workspace, &questions);
    for (target, source, question) in uses {
        match &answers[question] {
            Ok(true) => {}
            Ok(false) => diagnostics.push(source_diagnostic(
                target,
                source,
                "source pattern matches no files",
            )),
            Err(error) => diagnostics.push(source_diagnostic(target, source, error)),
        }
    }
}

fn pattern_affected_by(package: &str, source: &str, changed: &BTreeSet<String>) -> bool {
    if source.contains("..") {
        return true;
    }
    if changed.is_empty() {
        return false;
    }
    let trimmed = source.trim_start_matches("./");
    let full: Cow<'_, str> = if package.is_empty() {
        Cow::Borrowed(trimmed)
    } else {
        Cow::Owned(format!("{package}/{trimmed}"))
    };
    let prefix_end = full.find(['*', '?', '[', '{']).unwrap_or(full.len());
    let static_prefix = &full[..prefix_end];
    if static_prefix.is_empty() {
        return true;
    }
    changed.iter().any(|path| {
        let path = path.trim_start_matches("./");
        path == full.as_ref() || path.starts_with(static_prefix) || static_prefix.starts_with(path)
    })
}

/// Whether each `(package, source)` pattern matches a file, in order.
fn answer(workspace: &Path, questions: &[(&str, &str)]) -> Vec<Result<bool, String>> {
    // An expansion records what it reads in the analysis its thread is
    // running, so a caller inside one keeps every expansion on its thread.
    let workers = if crate::analysis::analysis_active() {
        1
    } else {
        crate::analysis::analysis_resource_pool()
            .limits()
            .cpu_slots
            .min(questions.len() / QUESTIONS_PER_WORKER)
    };
    if workers <= 1 {
        return questions
            .iter()
            .map(|(package, source)| matches_a_file(workspace, package, source))
            .collect();
    }
    let answers = questions
        .iter()
        .map(|_| OnceLock::new())
        .collect::<Vec<_>>();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some((package, source)) = questions.get(index) else {
                    break;
                };
                let _ = answers[index].set(matches_a_file(workspace, package, source));
            });
        }
    });
    answers
        .into_iter()
        .map(|answer| answer.into_inner().expect("every question was answered"))
        .collect()
}

/// Fewer questions than this per thread cost less to ask than a thread does
/// to start.
const QUESTIONS_PER_WORKER: usize = 16;

fn matches_a_file(workspace: &Path, package: &str, source: &str) -> Result<bool, String> {
    if glob::Pattern::escape(source) == source {
        return Ok(workspace.join(package).join(source).is_file());
    }
    crate::analysis::expand_globs_with_excludes(
        workspace,
        package,
        std::slice::from_ref(&source.to_string()),
        &[],
    )
    .map(|paths| paths.iter().any(|path| workspace.join(path).is_file()))
    .map_err(|error| format!("{error:#}"))
}

fn source_diagnostic(target: &GraphTarget, source: &str, message: &str) -> Diagnostic {
    Diagnostic::new(
        "missing_source",
        format!(
            "source `{source}` for target `{}`: {message}",
            target.label.id
        ),
    )
    .with_target(&target.label.id)
    .with_attribute("srcs")
    .with_repair(format!(
        "Create a matching source file or remove `{source}` from `srcs`"
    ))
}
