//! Folding a workspace path out of serialized JSON, and back in.

use std::path::Path;

/// Stands for the workspace path as commands see it, and as the filesystem
/// resolves it when that differs.
pub(in crate::commands::graph::analysis) const WORKSPACE: &str = "{{struo.workspace}}";
const MARKERS: [&str; 2] = [WORKSPACE, "{{struo.workspace.resolved}}"];

/// The workspace path as JSON text spells it.
#[derive(Clone)]
pub(in crate::commands::graph::analysis) struct Spellings {
    /// Each distinct spelling, longest first, with the marker it folds into.
    folds: Vec<(Vec<u8>, &'static str)>,
}

impl Spellings {
    pub(in crate::commands::graph::analysis) fn of(workspace: &Path) -> Option<Self> {
        let given = struo_core::command_path(workspace);
        let resolved = struo_core::command_path(&std::fs::canonicalize(workspace).ok()?);
        let mut folds = vec![(escaped(&given)?, MARKERS[0])];
        if resolved != given {
            folds.push((escaped(&resolved)?, MARKERS[1]));
        }
        folds.sort_by_key(|(spelling, _)| std::cmp::Reverse(spelling.len()));
        Some(Self { folds })
    }

    /// `json` with every whole occurrence of the workspace path replaced by
    /// its marker. `None` when the text already holds a marker, or still
    /// names the workspace afterwards, so that unfolding restores exactly
    /// what was folded.
    pub(in crate::commands::graph::analysis) fn fold(&self, json: &[u8]) -> Option<Vec<u8>> {
        if MARKERS
            .iter()
            .any(|marker| find(json, marker.as_bytes()).is_some())
        {
            return None;
        }
        let mut folded = Vec::with_capacity(json.len());
        let mut index = 0;
        'scan: while index < json.len() {
            for (spelling, marker) in &self.folds {
                if json[index..].starts_with(spelling)
                    && starts_path(json[..index].last().copied())
                    && ends_path(json.get(index + spelling.len()).copied())
                {
                    folded.extend_from_slice(marker.as_bytes());
                    index += spelling.len();
                    continue 'scan;
                }
            }
            folded.push(json[index]);
            index += 1;
        }
        self.folds
            .iter()
            .all(|(spelling, _)| find(&folded, spelling).is_none())
            .then_some(folded)
    }

    pub(in crate::commands::graph::analysis) fn unfold(&self, json: &[u8]) -> Vec<u8> {
        let mut unfolded = Vec::with_capacity(json.len());
        let mut index = 0;
        'scan: while index < json.len() {
            for marker in MARKERS {
                if json[index..].starts_with(marker.as_bytes()) {
                    // A checkout whose two spellings agree folded both into
                    // the first marker, and reads both back as its one path.
                    let spelling = self
                        .folds
                        .iter()
                        .find(|(_, candidate)| *candidate == marker)
                        .or(self.folds.first())
                        .map_or_default(|(spelling, _)| spelling.as_slice());
                    unfolded.extend_from_slice(spelling);
                    index += marker.len();
                    continue 'scan;
                }
            }
            unfolded.push(json[index]);
            index += 1;
        }
        unfolded
    }
}

/// `path` as it appears inside a JSON string.
fn escaped(path: &str) -> Option<Vec<u8>> {
    let quoted = serde_json::to_string(path).ok()?;
    let inner = quoted.get(1..quoted.len() - 1)?;
    (!inner.is_empty()).then(|| inner.as_bytes().to_vec())
}

pub(in crate::commands::graph::analysis) fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Whether a path can start after `previous`: not in the middle of a longer
/// path or name.
fn starts_path(previous: Option<u8>) -> bool {
    previous.is_none_or(|byte| {
        !byte.is_ascii_alphanumeric() && !matches!(byte, b'/' | b'\\' | b'.' | b'_' | b'-')
    })
}

/// Whether the path before `next` ends there: the boundaries
/// `canonical_action_value` accepts, as JSON text spells them.
fn ends_path(next: Option<u8>) -> bool {
    next.is_none_or(|byte| {
        byte.is_ascii_whitespace()
            || matches!(
                byte,
                b'/' | b'\\' | b'"' | b'\'' | b':' | b';' | b'=' | b','
            )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spellings(given: &str, resolved: Option<&str>) -> Spellings {
        let mut folds = vec![(escaped(given).unwrap(), MARKERS[0])];
        if let Some(resolved) = resolved {
            folds.push((escaped(resolved).unwrap(), MARKERS[1]));
        }
        folds.sort_by_key(|(spelling, _)| std::cmp::Reverse(spelling.len()));
        Spellings { folds }
    }

    #[test]
    fn whole_workspace_paths_fold_and_unfold_at_another_location() {
        let first = spellings("/w/app", None);
        let json =
            br#"{"a":"/w/app","b":"path+/w/app/crates/x","c":"/w/app/x:/w/app/y","d":"/usr/lib"}"#;
        let folded = first.fold(json).unwrap();
        assert_eq!(
            String::from_utf8(folded.clone()).unwrap(),
            r#"{"a":"{{struo.workspace}}","b":"path+{{struo.workspace}}/crates/x","c":"{{struo.workspace}}/x:{{struo.workspace}}/y","d":"/usr/lib"}"#
        );
        assert_eq!(first.unfold(&folded), json);
        assert_eq!(
            String::from_utf8(spellings("/srv/clones/b", None).unfold(&folded)).unwrap(),
            r#"{"a":"/srv/clones/b","b":"path+/srv/clones/b/crates/x","c":"/srv/clones/b/x:/srv/clones/b/y","d":"/usr/lib"}"#
        );
    }

    #[test]
    fn text_that_cannot_be_restored_exactly_does_not_fold() {
        let workspace = spellings("/w/app", None);
        // A sibling whose name starts like the workspace, a path that only
        // contains it, and text that already holds a marker.
        for json in [
            &br#"{"a":"/w/app","b":"/w/app-old/x"}"#[..],
            br#"{"a":"/mnt/w/app/x"}"#,
            br#"{"a":"/w/app","b":"{{struo.workspace}}"}"#,
        ] {
            assert!(
                workspace.fold(json).is_none(),
                "{}",
                String::from_utf8_lossy(json)
            );
        }
        assert!(workspace.fold(br#"{"a":"/elsewhere"}"#).is_some());
    }

    #[test]
    fn a_resolved_spelling_keeps_its_own_marker() {
        let first = spellings("/link/app", Some("/real/disk/app"));
        let json = br#"{"path":"/link/app/Cargo.toml","resolved":"/real/disk/app/Cargo.toml"}"#;
        let folded = first.fold(json).unwrap();
        assert_eq!(first.unfold(&folded), json);
        assert_eq!(
            String::from_utf8(spellings("/b", Some("/private/b")).unfold(&folded)).unwrap(),
            r#"{"path":"/b/Cargo.toml","resolved":"/private/b/Cargo.toml"}"#
        );
        // A reader with one spelling reads both markers as it.
        assert_eq!(
            String::from_utf8(spellings("/b", None).unfold(&folded)).unwrap(),
            r#"{"path":"/b/Cargo.toml","resolved":"/b/Cargo.toml"}"#
        );
    }
}
