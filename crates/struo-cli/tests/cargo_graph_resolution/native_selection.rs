use super::*;

#[test]
fn cargo_dependencies_rejects_native_selection_without_changing_source_locks() {
    reject_native_selection("cargo_dependencies", "");
}

#[test]
fn cargo_vendored_workspace_rejects_native_selection_without_changing_source_locks() {
    reject_native_selection("cargo_workspace", "");
}

#[test]
fn cargo_vendored_workspace_patch_cannot_escape_to_native_selection() {
    reject_native_selection(
        "cargo_workspace",
        "[patch.crates-io]\ndep={path='replacement'}\n",
    );
}

#[test]
fn cargo_vendored_workspace_replace_cannot_escape_to_native_selection() {
    reject_native_selection(
        "cargo_workspace",
        "[replace]\n'dep:1.0.0'={path='replacement'}\n",
    );
}

fn reject_native_selection(kind: &str, overrides: &str) {
    for locked in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        write_file(root.path(), "Cargo.toml", &format!("[package]\nname='app'\nversion='1.0.0'\nedition='2021'\n[dependencies]\ndep='1'\n{overrides}"));
        write_file(root.path(), "src/lib.rs", "");
        write_file(
            root.path(),
            "replacement/Cargo.toml",
            "[package]\nname='dep'\nversion='1.0.0'\nedition='2021'\n",
        );
        write_file(root.path(), "replacement/src/lib.rs", "");
        let vendor = if kind == "cargo_workspace" {
            "[target.attrs]\nvendor_dir='vendor'\n"
        } else {
            ""
        };
        write_file(root.path(), "struo.toml", &format!("[[target]]\nname='seed'\nkind='{kind}'\nsrcs=['Cargo.toml','Cargo.lock']\n{vendor}"));
        let lock = b"# Retained native bytes\r\nversion = 4\r\n\r\n[[package]]\r\nname = 'app'\r\nversion = '1.0.0'\r\n";
        if locked {
            std::fs::write(root.path().join("Cargo.lock"), lock).unwrap();
        }
        write_file(tools.path(), "cargo", "#!/bin/sh\nprintf invoked >> \"$0.invoked\"\nprintf 'native lock mutation\\n' > Cargo.lock\necho 'native Cargo selection forbidden' >&2\nexit 87\n");
        let cargo = tools.path().join("cargo");
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::join_paths(
            [tools.path().to_path_buf()]
                .into_iter()
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_struo"))
            .current_dir(root.path())
            .args(["--format", "json", "build", "seed"])
            .env("PATH", path)
            .env("CARGO", &cargo)
            .env("CARGO_HOME", home.path().join("cargo"))
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("STRUO_CACHE_PROVIDER", "local")
            .env("STRUO_CHANGE_TRACKER", "0")
            .output()
            .unwrap();
        let diagnostic = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!output.status.success(), "{kind}: {diagnostic}");
        assert!(
            !tools.path().join("cargo.invoked").exists(),
            "{kind} invoked native Cargo: {diagnostic}"
        );
        assert!(
            diagnostic.contains("native Cargo dependency selection is disabled")
                && diagnostic.contains("cargo_workspace without vendor_dir")
                && diagnostic.contains("metadata_file")
                && diagnostic.contains("resolver_inputs"),
            "{kind}: {diagnostic}"
        );
        if locked {
            assert_eq!(std::fs::read(root.path().join("Cargo.lock")).unwrap(), lock);
        } else {
            assert!(!root.path().join("Cargo.lock").exists());
        }
    }
}
