#![cfg(any(target_os = "linux", target_vendor = "apple"))]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};
use struo_cas::Digest;
use struo_core::{SourceChange, SourceState, SourceTransaction, SourceUpdate, WorkspacePath};

fn invoke(root: &Path, arguments: &[&str], stdin: Option<&[u8]>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_struo"));
    command.env_clear();
    if let Some(path) = std::env::var_os("PATH") {
        command.env("PATH", path);
    }
    command
        .current_dir(root.join("workspace"))
        .env("HOME", root)
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .args(["--format", "json", "--cpu-limit", "1", "edit"])
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    if let Some(bytes) = stdin {
        // Rejection can close the pipe before the bounded reader consumes it all.
        let _ = child.stdin.take().unwrap().write_all(bytes);
    } else {
        drop(child.stdin.take());
    }
    child.wait_with_output().unwrap()
}

#[allow(clippy::needless_pass_by_value)]
fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[allow(clippy::needless_pass_by_value)]
fn rejected(output: Output, message: &str) {
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(message), "{stderr}");
}

fn fixture() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(workspace.join("outputs")).unwrap();
    std::fs::write(workspace.join("replace"), b"old").unwrap();
    std::fs::write(workspace.join("delete"), b"gone").unwrap();
    std::fs::write(workspace.join("outputs/new"), b"new").unwrap();
    let transaction = SourceTransaction {
        guards: vec![],
        directories: vec![],
        reads: vec![],
        updates: vec![
            update("replace", Some(b"old"), true),
            update("delete", Some(b"gone"), false),
            update("create", None, true),
        ],
    };
    std::fs::write(
        workspace.join("proposal.json"),
        serde_json::to_vec(&transaction).unwrap(),
    )
    .unwrap();
    root
}

fn update(destination: &str, before: Option<&[u8]>, output: bool) -> SourceUpdate {
    SourceUpdate {
        destination: WorkspacePath::try_from(destination).unwrap(),
        expected: before.map_or(SourceState::Absent, SourceState::of_bytes),
        change: if output {
            SourceChange::Output {
                path: WorkspacePath::try_from("new").unwrap(),
                digest: Digest::of_bytes(b"new"),
            }
        } else {
            SourceChange::Delete
        },
    }
}

fn snapshot(workspace: &Path) -> Vec<(std::path::PathBuf, Option<Vec<u8>>)> {
    let mut entries: Vec<_> = walkdir::WalkDir::new(workspace)
        .into_iter()
        .map(|entry| {
            let entry = entry.unwrap();
            let contents = entry
                .file_type()
                .is_file()
                .then(|| std::fs::read(entry.path()).unwrap());
            (
                entry.path().strip_prefix(workspace).unwrap().to_owned(),
                contents,
            )
        })
        .collect();
    entries.sort();
    entries
}

#[test]
fn check_is_read_only_then_explicit_apply_replaces_creates_and_deletes() {
    let root = fixture();
    let workspace = root.path().join("workspace");
    let before = snapshot(&workspace);
    let args = ["sources", "--file", "proposal.json", "--outputs", "outputs"];
    let checked = success(invoke(
        root.path(),
        &[&args[..], &["--check"]].concat(),
        None,
    ));
    assert_eq!(checked["applied"], false);
    assert_eq!(checked["proposal"]["updates"][0]["destination"], "create");
    assert_eq!(snapshot(&workspace), before);
    assert!(!workspace.join(".struo").exists());
    let applied = success(invoke(root.path(), &args, None));
    assert_eq!(applied["applied"], true);
    assert_eq!(applied["proposal"], checked["proposal"]);
    assert_eq!(std::fs::read(workspace.join("replace")).unwrap(), b"new");
    assert_eq!(std::fs::read(workspace.join("create")).unwrap(), b"new");
    assert!(!workspace.join("delete").exists());
    assert_eq!(
        std::fs::read(workspace.join("outputs/new")).unwrap(),
        b"new"
    );
    assert_eq!(
        success(invoke(root.path(), &["recover-sources"], None)),
        json!({"recovered": false})
    );
}

#[test]
fn stale_preimage_rejects_the_whole_proposal_from_stdin() {
    let root = fixture();
    let workspace = root.path().join("workspace");
    let proposal = std::fs::read(workspace.join("proposal.json")).unwrap();
    success(invoke(
        root.path(),
        &["sources", "--outputs", "outputs", "--check"],
        Some(&proposal),
    ));
    std::fs::write(workspace.join("replace"), b"intervening edit").unwrap();
    rejected(
        invoke(
            root.path(),
            &["sources", "--outputs", "outputs"],
            Some(&proposal),
        ),
        "source precondition changed",
    );
    assert_eq!(
        std::fs::read(workspace.join("replace")).unwrap(),
        b"intervening edit"
    );
    assert_eq!(std::fs::read(workspace.join("delete")).unwrap(), b"gone");
    assert!(!workspace.join("create").exists());
}

#[test]
fn rejects_invalid_proposal_and_cli_paths_without_writes() {
    let root = fixture();
    let workspace = root.path().join("workspace");
    let before = snapshot(&workspace);
    for field in ["destination", "output"] {
        for path in ["../outside", "/outside"] {
            let mut proposal = serde_json::to_value(SourceTransaction {
                guards: vec![],
                directories: vec![],
                reads: vec![],
                updates: vec![update("create", None, true)],
            })
            .unwrap();
            if field == "destination" {
                proposal["updates"][0]["destination"] = json!(path);
            } else {
                proposal["updates"][0]["change"]["path"] = json!(path);
            }
            rejected(
                invoke(
                    root.path(),
                    &["sources", "--outputs", "outputs"],
                    Some(&serde_json::to_vec(&proposal).unwrap()),
                ),
                "invalid source proposal JSON",
            );
        }
    }
    std::fs::create_dir(root.path().join("outside")).unwrap();
    std::os::unix::fs::symlink(root.path().join("outside"), workspace.join("escape")).unwrap();
    for outputs in ["../outside", "escape"] {
        rejected(
            invoke(
                root.path(),
                &["sources", "--outputs", outputs, "--check"],
                Some(b"{\"updates\":[]}"),
            ),
            "inside the workspace",
        );
    }
    std::fs::remove_file(workspace.join("escape")).unwrap();
    assert_eq!(snapshot(&workspace), before);
}

#[test]
fn bounds_file_and_stdin_before_deserialization_and_honors_memory_budget() {
    let root = fixture();
    let workspace = root.path().join("workspace");
    let oversized = vec![b' '; 512 * 1024 + 1];
    std::fs::write(workspace.join("large.json"), &oversized).unwrap();
    let before = snapshot(&workspace);
    rejected(
        invoke(
            root.path(),
            &[
                "sources",
                "--outputs",
                "outputs",
                "--file",
                "large.json",
                "--check",
            ],
            None,
        ),
        "source proposal exceeds 512 KiB",
    );
    rejected(
        invoke(
            root.path(),
            &["sources", "--outputs", "outputs", "--check"],
            Some(&oversized),
        ),
        "source proposal exceeds 512 KiB",
    );
    rejected(
        invoke(
            root.path(),
            &[
                "--memory-limit",
                "1MiB",
                "sources",
                "--outputs",
                "outputs",
                "--file",
                "proposal.json",
                "--check",
            ],
            None,
        ),
        "reserving source proposal read memory",
    );
    assert_eq!(snapshot(&workspace), before);
}

#[test]
fn bounds_accepted_byte_size_nested_name_lists_from_file_and_stdin() {
    let root = fixture();
    let workspace = root.path().join("workspace");
    for field in ["entries", "exclude"] {
        let raw = format!(
            "{{\"updates\":[],\"directories\":[{{\"path\":\"\",{}\"{field}\":[{}]}}]}}",
            if field == "exclude" {
                "\"entries\":[],"
            } else {
                ""
            },
            vec!["\"\""; 170_000].join(",")
        );
        assert!(raw.len() <= 512 * 1024);
        std::fs::write(workspace.join("many-names.json"), &raw).unwrap();
        let before = snapshot(&workspace);
        for from_file in [false, true] {
            let mut arguments = vec![
                "--memory-limit",
                "4MiB",
                "sources",
                "--outputs",
                "outputs",
                "--check",
            ];
            if from_file {
                arguments.extend(["--file", "many-names.json"]);
            }
            rejected(
                invoke(
                    root.path(),
                    &arguments,
                    (!from_file).then_some(raw.as_bytes()),
                ),
                "too many source transaction records",
            );
        }
        rejected(
            invoke(
                root.path(),
                &[
                    "--memory-limit",
                    "1MiB",
                    "sources",
                    "--outputs",
                    "outputs",
                    "--check",
                ],
                Some(raw.as_bytes()),
            ),
            "reserving source proposal read memory",
        );
        assert_eq!(snapshot(&workspace), before);
    }
}

#[test]
fn literal_backslash_directory_entries_and_exclusions_round_trip_through_cli() {
    let root = fixture();
    let workspace = root.path().join("workspace");
    for name in ["notes\\kept", "notes\\ignored"] {
        std::fs::write(workspace.join(name), b"unrelated").unwrap();
    }
    let mut proposal: Value =
        serde_json::from_slice(&std::fs::read(workspace.join("proposal.json")).unwrap()).unwrap();
    proposal["directories"] = json!([{
        "path": "",
        "entries": ["delete", "notes\\kept", "outputs", "proposal.json", "replace"],
        "exclude": [".struo", "notes\\ignored"]
    }]);
    std::fs::write(
        workspace.join("proposal.json"),
        serde_json::to_vec(&proposal).unwrap(),
    )
    .unwrap();
    let arguments = ["sources", "--file", "proposal.json", "--outputs", "outputs"];
    let before = snapshot(&workspace);
    let checked = success(invoke(
        root.path(),
        &[&arguments[..], &["--check"]].concat(),
        None,
    ));
    assert_eq!(snapshot(&workspace), before);
    let applied = success(invoke(root.path(), &arguments, None));
    assert_eq!(applied["proposal"], checked["proposal"]);
    for name in ["notes\\kept", "notes\\ignored"] {
        assert_eq!(std::fs::read(workspace.join(name)).unwrap(), b"unrelated");
    }
}

#[test]
fn bounds_repeated_empty_map_keys_from_file_and_stdin() {
    let root = fixture();
    let workspace = root.path().join("workspace");
    let raw = [
        "{\"updates\":[{\"destination\":\"lock\",\"expected\":{\"kind\":\"absent\"},\"change\":{\"kind\":\"delete\",\"x\":{",
        &vec!["\"\":0"; 80_000].join(","),
        "}}}]}",
    ].concat();
    assert!(raw.len() < 512 * 1024);
    std::fs::write(workspace.join("many-keys.json"), &raw).unwrap();
    let before = snapshot(&workspace);
    for from_file in [false, true] {
        let mut arguments = vec![
            "--memory-limit",
            "4MiB",
            "sources",
            "--outputs",
            "outputs",
            "--check",
        ];
        if from_file {
            arguments.extend(["--file", "many-keys.json"]);
        }
        rejected(
            invoke(
                root.path(),
                &arguments,
                (!from_file).then_some(raw.as_bytes()),
            ),
            "too many source transaction map entries",
        );
    }
    assert_eq!(snapshot(&workspace), before);
}
