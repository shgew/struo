use super::*;
use serde_json::json;

#[test]
fn cargo_solver_rebinds_removed_path_references_like_native_cargo() {
    for replacement in [false, true] {
        assert_removed_path_references(replacement);
    }
}

fn assert_removed_path_references(replacement: bool) {
    let source = "registry+https://github.com/rust-lang/crates.io-index";
    let packages = json!([
        {"name": "common", "version": "1.0.0", "source": source},
        {"name": "common", "version": "2.0.0", "source": source},
        {"name": "left", "version": "1.0.0", "source": source,
            "dependencies": [{"name": "common", "req": "2", "source": source}]},
        {"name": "right", "version": "1.0.0", "source": source,
            "dependencies": [{"name": "common", "req": "1", "source": source}]}
    ]);
    let native = NativeRegistry::new(&packages);
    let root = native.root.path();
    std::fs::create_dir_all(root.join("local/src")).unwrap();
    std::fs::write(root.join("local/src/lib.rs"), "").unwrap();
    std::fs::write(
        root.join("local/Cargo.toml"),
        "[package]\nname='common'\nversion='2.0.0'\nedition='2021'\n",
    )
    .unwrap();
    let manifest = "[workspace]\nresolver='2'\nexclude=['local']\n[package]\nname='fixture-root'\nversion='0.1.0'\nedition='2021'\n[dependencies]\n";
    let dependency = if replacement {
        "common='2'\n"
    } else {
        "common={path='local'}\n"
    };
    let replace = if replacement {
        "[replace]\n'common:2.0.0'={path='local'}\n"
    } else {
        ""
    };
    std::fs::write(
        root.join("Cargo.toml"),
        format!("{manifest}{dependency}left='1'\nright='1'\n{replace}"),
    )
    .unwrap();
    let metadata = || {
        Command::new("cargo")
            .args(["metadata", "--offline", "--format-version", "1"])
            .current_dir(root)
            .env("CARGO_HOME", root.join("cargo-home"))
            .output()
            .unwrap()
    };
    let seeded = metadata();
    assert!(
        seeded.status.success(),
        "{}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    let previous = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
    std::fs::remove_dir_all(root.join("local")).unwrap();
    std::fs::write(root.join("Cargo.toml"), format!("{manifest}common='*'\n")).unwrap();
    let output = metadata();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let current: toml::Value =
        toml::from_str(&std::fs::read_to_string(root.join("Cargo.lock")).unwrap()).unwrap();
    let selected = current["package"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"].as_str() == Some("common"))
        .unwrap();
    assert_eq!(selected["version"].as_str(), Some("2.0.0"));
    let result = eval_prelude_source_to_repr(format!(r#"
{prelude}
s = {source:?}
root = {{"name": "fixture-root", "version": "0.1.0", "source": "path+root", "workspace_member": True, "dependencies": [{{"name": "common", "source": s}}]}}
locked = _cargo_lock_packages(toml_decode({previous:?}), retain_replacements = True)
answer = _cargo_resolve_versions([{{"name": "fixture-root", "source": "path+root"}}], json_decode({packages:?}) + [root], locked = locked, local_packages = [root])
result = repr((answer["status"], [p["version"] for p in answer.get("packages", []) if p["name"] == "common"], [p["name"] for p in locked if p["source"] == "" and p["name"] == "common"]))
"#, prelude=all_prelude_source(), packages=packages.to_string())).unwrap();
    assert_eq!(result, r#"("resolved", ["2.0.0"], ["common"])"#);
    if replacement {
        let error = eval_prelude_source_to_repr(format!(
            r"
{prelude}
locked = _cargo_lock_packages(toml_decode({previous:?}))
result = repr(_cargo_resolve_versions([], [], locked = locked))
",
            prelude = all_prelude_source()
        ))
        .unwrap_err();
        assert!(error.contains("retain_replacements = True"), "{error}");
    }
}
