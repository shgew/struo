use super::git_sources::{commit, git};
use super::*;

#[test]
fn cargo_git_readme_discovery_follows_only_links_to_files() {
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
        "pub const README: &str = env!(\"CARGO_PKG_README\");\n",
    );
    write_file(repository.path(), "README.txt", "fallback");
    write_file(repository.path(), "docs/intro", "linked");
    let link = repository.path().join("README.md");
    for (target, expected) in [
        ("docs", "README.txt"),
        ("docs/missing", "README.txt"),
        ("docs/intro", "README.md"),
    ] {
        std::os::unix::fs::symlink(target, &link).unwrap();
        let revision = commit(repository.path());
        std::fs::remove_file(&link).unwrap();
        let app = tempfile::tempdir().unwrap();
        write_file(app.path(), "Cargo.toml", &format!("[package]\nname='app'\nversion='1.0.0'\nedition='2021'\n[dependencies]\ndep={{git='file://{}',rev='{revision}'}}\n", repository.path().display()));
        write_file(
            app.path(),
            "src/main.rs",
            "fn main() { print!(\"{}\", dep::README); }\n",
        );
        let actual = Command::new(env!("CARGO_BIN_EXE_struo"))
            .current_dir(app.path())
            .args(["build", "cargo_app_bin_app"])
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("CARGO", "/native-cargo-must-not-run")
            .output()
            .unwrap();
        success(&actual);
        let binary = Command::new(app.path().join(".struo/out/cargo_app_bin_app/app"))
            .output()
            .unwrap();
        success(&binary);
        assert_eq!(binary.stdout, expected.as_bytes(), "{target}");
    }
}

#[test]
fn cargo_git_submodules_follow_gitlinks_and_restore_without_origins() {
    let root = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let child = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write_file(child.path(), "answer.txt", "42\n");
    commit(child.path());
    write_file(
        repository.path(),
        "Cargo.toml",
        "[package]\nname='dep'\nversion='1.0.0'\nedition='2021'\n",
    );
    write_file(
        repository.path(),
        "src/lib.rs",
        "pub fn value() -> &'static str { include_str!(\"../vendor/answer.txt\") }\n",
    );
    commit(repository.path());
    git(
        repository.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "--quiet",
            &format!("file://{}", child.path().display()),
            "vendor",
        ],
    );
    let revision = commit(repository.path());
    write_file(child.path(), "answer.txt", "99\n");
    commit(child.path());
    write_file(root.path(), "Cargo.toml", &format!("[package]\nname='app'\nversion='1.0.0'\nedition='2021'\n[dependencies]\ndep={{git='file://{}',rev='{revision}'}}\n", repository.path().display()));
    write_file(
        root.path(),
        "src/main.rs",
        "fn main() { print!(\"{}\", dep::value()); }\n",
    );
    let native = Command::new("cargo")
        .current_dir(root.path())
        .args(["run", "--quiet"])
        .env("CARGO_HOME", home.path().join("native"))
        .env("CARGO_TARGET_DIR", home.path().join("native-target"))
        .output()
        .unwrap();
    success(&native);
    assert_eq!(native.stdout, b"42\n");
    std::fs::remove_file(root.path().join("Cargo.lock")).unwrap();
    for replay in [false, true] {
        if replay {
            std::fs::remove_dir_all(repository.path()).unwrap();
            std::fs::remove_dir_all(child.path()).unwrap();
            std::fs::remove_dir_all(root.path().join(".struo/out")).unwrap();
        }
        let actual = Command::new(env!("CARGO_BIN_EXE_struo"))
            .current_dir(root.path())
            .args(["--format", "json", "build", "cargo_app_bin_app"])
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("CARGO", "/native-cargo-must-not-run")
            .env("CARGO_HOME", home.path().join("empty"))
            .output()
            .unwrap();
        success(&actual);
        let binary = Command::new(root.path().join(".struo/out/cargo_app_bin_app/app"))
            .output()
            .unwrap();
        success(&binary);
        assert_eq!(binary.stdout, b"42\n");
        assert!(!root.path().join("Cargo.lock").exists());
    }
}
