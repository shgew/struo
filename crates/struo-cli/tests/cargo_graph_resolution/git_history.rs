use super::git_sources::{commit, git};
use super::*;

#[test]
fn cargo_git_historical_short_revision_matches_native_and_replays_offline() {
    historical_revision("short");
}

#[test]
fn cargo_git_short_object_prefix_does_not_select_a_hexadecimal_branch() {
    historical_revision("short-collision");
}

#[test]
fn cargo_git_short_object_ancestry_does_not_select_a_hexadecimal_branch() {
    historical_revision("short-ancestor-collision");
}

#[test]
fn cargo_git_remote_branch_ancestor_matches_native_and_replays_offline() {
    historical_revision("ancestor");
}

#[test]
fn cargo_git_remote_head_ancestor_matches_native_and_replays_offline() {
    historical_revision("remote-head");
}

#[test]
fn cargo_git_annotated_tag_expression_matches_native_and_replays_offline() {
    historical_revision("tag");
}

#[allow(clippy::too_many_lines)]
fn historical_revision(mode: &str) {
    let root = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write_file(
        repository.path(),
        "Cargo.toml",
        "[package]\nname='dep'\nversion='1.0.0'\nedition='2021'\n",
    );
    write_file(
        repository.path(),
        "src/lib.rs",
        "pub fn value() -> u32 { 42 }\n",
    );
    let mut revision = commit(repository.path());
    git(repository.path(), &["branch", "-M", "main"]);
    if mode == "ancestor" {
        git(repository.path(), &["branch", "topic"]);
    }
    git(
        repository.path(),
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "tag",
            "-a",
            "-m",
            "fixture",
            "release/answer+42",
        ],
    );
    write_file(
        repository.path(),
        "src/lib.rs",
        "compile_error!(\"selected a newer commit instead of the requested history\");\n",
    );
    let latest = commit(repository.path());
    if mode == "ancestor" {
        git(repository.path(), &["checkout", "-q", "topic"]);
        write_file(
            repository.path(),
            "src/lib.rs",
            "pub fn value() -> u32 { 17 }\n",
        );
        revision = commit(repository.path());
        write_file(
            repository.path(),
            "src/lib.rs",
            "compile_error!(\"selected the topic tip instead of its ancestor\");\n",
        );
        commit(repository.path());
        git(repository.path(), &["checkout", "-q", "main"]);
    } else if mode == "short-collision" {
        git(repository.path(), &["branch", &revision[..7]]);
    } else if mode == "short-ancestor-collision" {
        write_file(
            repository.path(),
            "src/lib.rs",
            "compile_error!(\"selected the hexadecimal branch ancestry\");\n",
        );
        commit(repository.path());
        git(repository.path(), &["branch", &latest[..7]]);
    }
    let expression = match mode {
        "short" | "short-collision" => revision[..7].to_owned(),
        "short-ancestor-collision" => format!("{}~1", &latest[..7]),
        "ancestor" => "origin/topic~1".to_owned(),
        "remote-head" => "origin/HEAD~1".to_owned(),
        "tag" => "release/answer+42^{commit}".to_owned(),
        _ => unreachable!(),
    };
    write_file(root.path(), "Cargo.toml", &format!("[package]\nname='app'\nversion='1.0.0'\nedition='2021'\n[dependencies]\ndep={{git='file://{}',rev='{expression}'}}\n", repository.path().display()));
    write_file(
        root.path(),
        "src/main.rs",
        "fn main() { println!(\"{}\", dep::value()); }\n",
    );
    let native = Command::new("cargo")
        .current_dir(root.path())
        .arg("generate-lockfile")
        .env("CARGO_HOME", home.path().join("native"))
        .output()
        .unwrap();
    success(&native);
    let native_lock = std::fs::read_to_string(root.path().join("Cargo.lock")).unwrap();
    assert!(
        native_lock.contains(&format!("#{revision}")),
        "{native_lock}"
    );
    std::fs::remove_file(root.path().join("Cargo.lock")).unwrap();
    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_struo"))
            .current_dir(root.path())
            .args(["--format", "json"])
            .args(args)
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("CARGO", "/native-cargo-must-not-run")
            .env("CARGO_HOME", home.path().join("empty"))
            .output()
            .unwrap()
    };
    for replay in [false, true] {
        if replay {
            std::fs::remove_dir_all(repository.path()).unwrap();
            std::fs::remove_dir_all(root.path().join(".struo/out")).unwrap();
        }
        success(&invoke(&["build", "cargo_app_bin_app"]));
        let binary = Command::new(root.path().join(".struo/out/cargo_app_bin_app/app"))
            .output()
            .unwrap();
        success(&binary);
        assert_eq!(
            binary.stdout,
            if mode == "ancestor" { b"17\n" } else { b"42\n" }
        );
        assert!(!root.path().join("Cargo.lock").exists());
        if replay && mode == "ancestor" {
            for (path, expected) in [
                ("Cargo.toml", true),
                ("src/main.rs", true),
                ("unrelated.txt", false),
            ] {
                let affected = invoke(&["query", "affected-tests", "--changed-path", path]);
                success(&affected);
                let tests: serde_json::Value = serde_json::from_slice(&affected.stdout).unwrap();
                assert_eq!(
                    tests
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|test| test["id"] == "cargo_app_bin_app_unit_tests"),
                    expected,
                    "{path}: {tests}"
                );
            }
        }
    }
}
