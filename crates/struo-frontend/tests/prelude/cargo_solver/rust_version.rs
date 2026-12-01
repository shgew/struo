use super::*;
use serde_json::json;

#[test]
fn cargo_solver_rust_version_fallback_matches_native_workspace_policy() {
    let source = "registry+https://github.com/rust-lang/crates.io-index";
    let packages = json!([
        {"name": "dep", "version": "1.0.0", "source": source, "rust_version": "1.60"},
        {"name": "dep", "version": "1.1.0", "source": source, "rust_version": "1.80"},
        {"name": "dep", "version": "1.2.0", "source": source, "rust_version": "1.95"}
    ]);
    for (resolver, policy, versions, requirement, pinned, expected) in [
        ("3", None, vec!["1.70"], "1", false, "1.0.0"),
        ("2", None, vec!["1.70"], "1", false, "1.2.0"),
        ("2", Some("fallback"), vec!["1.70"], "1", false, "1.0.0"),
        ("3", Some("allow"), vec!["1.70"], "1", false, "1.2.0"),
        ("3", None, vec!["1.60", "1.85"], ">=1.1", false, "1.1.0"),
        ("3", None, vec!["1.70"], ">=1.1", false, "1.2.0"),
        ("3", None, vec!["1.70"], "1", true, "1.2.0"),
    ] {
        let native = NativeRegistry::new(&packages);
        if let Some(policy) = policy {
            use std::io::Write;
            writeln!(
                std::fs::OpenOptions::new()
                    .append(true)
                    .open(native.root.path().join(".cargo/config.toml"))
                    .unwrap(),
                "[resolver]\nincompatible-rust-versions = {policy:?}"
            )
            .unwrap();
        }
        let roots = json!([{"name": "dep", "source": source, "req": requirement}]);
        if pinned {
            native
                .metadata(&json!([{"name": "dep", "source": source, "req": "=1.2.0"}]))
                .unwrap();
        }
        let mut manifest = format!("[workspace]\nresolver={resolver:?}\nmembers=['member']\n[package]\nname='fixture-root'\nversion='0.1.0'\nedition='2021'\nrust-version={:?}\n", versions[0]);
        manifest += &NativeRegistry::dependencies(&roots);
        std::fs::create_dir_all(native.root.path().join("member/src")).unwrap();
        std::fs::write(native.root.path().join("member/src/lib.rs"), "").unwrap();
        std::fs::write(
            native.root.path().join("member/Cargo.toml"),
            format!(
                "[package]\nname='member'\nversion='0.1.0'\nedition='2021'\nrust-version={:?}\n",
                versions.last().unwrap()
            ),
        )
        .unwrap();
        let metadata = native.metadata_with_manifest(&manifest).unwrap();
        let native_version = metadata["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "dep")
            .unwrap()["version"]
            .clone();
        assert_eq!(
            native_version, expected,
            "native resolver={resolver} policy={policy:?} versions={versions:?}"
        );
        let members = versions.iter().enumerate().map(|(i, version)| json!({"name": format!("member{i}"), "version": "1.0.0", "source": format!("path+member{i}"), "workspace_member": true, "rust_version": version, "dependencies": if i == 0 { roots.clone() } else {json!([])}})).collect::<Vec<_>>();
        let mut all = packages.as_array().unwrap().clone();
        all.extend(members);
        let locked = if pinned {
            json!([packages[2]])
        } else {
            json!([])
        };
        let answer: serde_json::Value = serde_json::from_str(&eval_prelude_source_to_repr(format!(r#"
{prelude}
packages = json_decode({packages:?})
before = repr(packages)
answer = _cargo_resolve_manifest_graph(packages, [{{"name": "member0", "source": "path+member0"}}], resolver = {resolver:?}, {policy}locked = json_decode({locked:?}))
result = _json_encode(dict(answer, unchanged = repr(packages) == before))
"#, prelude=all_prelude_source(), packages=json!(all).to_string(), policy=policy.map_or(String::new(), |p| format!("incompatible_rust_versions = {p:?}, ")), locked=locked.to_string())).unwrap()).unwrap();
        assert_eq!(answer["status"], "resolved", "{answer}");
        let actual = answer["selection"]["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "dep")
            .unwrap();
        assert_eq!(
            actual["version"], native_version,
            "resolver={resolver} policy={policy:?} versions={versions:?}"
        );
        assert_eq!(answer["unchanged"], true);
    }
}

#[test]
fn cargo_solver_rust_version_uses_observed_compiler_and_backtracks_for_features() {
    let source = "registry+https://github.com/rust-lang/crates.io-index";
    let compiler = Command::new("rustc").arg("--version").output().unwrap();
    assert!(compiler.status.success());
    let compiler = String::from_utf8(compiler.stdout).unwrap();
    let compiler = compiler.split_whitespace().nth(1).unwrap();
    for (declared, features, expected) in [(None, false, "1.1.0"), (Some("1.70"), true, "1.1.0")] {
        let packages = json!([
            {"name": "dep", "version": "1.0.0", "source": source, "rust_version": "1.60"},
            {"name": "dep", "version": "1.1.0", "source": source, "rust_version": "1.80", "features": {"required": []}},
            {"name": "dep", "version": "1.2.0", "source": source, "rust_version": "1.9999"}
        ]);
        let native = NativeRegistry::new(&packages);
        let roots = json!([{"name": "dep", "source": source, "req": "1", "features": if features {vec!["required"]} else {vec![]}}]);
        let manifest = "[workspace]\nresolver='3'\n[package]\nname='fixture-root'\nversion='0.1.0'\nedition='2021'\n".to_owned()
            + &declared.map_or(String::new(), |v| format!("rust-version={v:?}\n"))
            + &NativeRegistry::dependencies(&roots);
        let metadata = native.metadata_with_manifest(&manifest).unwrap();
        let selected = metadata["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "dep")
            .unwrap();
        assert_eq!(selected["version"], expected);
        let root = json!({"name": "root", "version": "1.0.0", "source": "path+root", "workspace_member": true, "rust_version": declared, "dependencies": roots});
        let mut packages = packages.as_array().unwrap().clone();
        packages.push(root);
        let answer: serde_json::Value = serde_json::from_str(&eval_prelude_source_to_repr(format!(r#"
{prelude}
packages = json_decode({packages:?})
roots = [{{"name": "root", "source": "path+root"}}]
missing = _cargo_resolve_manifest_graph(packages, roots, resolver = "3")
answer = _cargo_resolve_manifest_graph(packages, roots, resolver = "3", rustc_version = {compiler:?})
result = _json_encode({{"missing": missing["status"], "answer": answer}})
"#, prelude=all_prelude_source(), packages=json!(packages).to_string())).unwrap()).unwrap();
        assert_eq!(
            answer["missing"],
            if declared.is_none() {
                "missing_rust_version"
            } else {
                "resolved"
            }
        );
        assert_eq!(answer["answer"]["status"], "resolved", "{answer}");
        let selected = answer["answer"]["selection"]["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "dep")
            .unwrap();
        assert_eq!(selected["version"], expected);
    }
}

#[test]
fn cargo_solver_rust_version_bounds_work_and_preserves_order_independence() {
    let answer = solve(
        r#"
root = {"name": "dep", "source": "registry+fixture"}
packages = [{"name": "dep", "source": "registry+fixture", "version": "1.0.0", "rust_version": "1.80.1"}, {"name": "dep", "source": "registry+fixture", "version": "1.1.0", "rust_version": "1.81"}]
before = repr(packages)
answers = [_cargo_resolve_versions([root], packages, rust_versions = [compiler])["packages"][0]["version"] for compiler in ["1.80", "1.80.1-nightly", "1.81.0", "2.0.0"]]
unknown = dict(packages[1])
unknown.pop("rust_version")
unknown_answer = _cargo_resolve_versions([root], [packages[0], unknown], rust_versions = ["1.80.1"])
first = _cargo_resolve_versions([root], packages, rust_versions = ["1.80.1", "1.81"])
second = _cargo_resolve_versions([root], list(reversed(packages)), rust_versions = ["1.81", "1.80.1"])
wide = _cargo_resolve_versions([root], packages, rust_versions = ["1.80"] * 500, max_work = 1000)
long = _cargo_resolve_versions([root], [dict(packages[0], rust_version = "1" * 1001)], max_work = 1000)
result = repr((answers, unknown_answer["packages"][0]["version"], first == second, before == repr(packages), wide["status"], long["status"]))
"#,
    );
    assert_eq!(
        answer,
        r#"(["1.1.0", "1.0.0", "1.1.0", "1.1.0"], "1.1.0", True, True, "limit", "limit")"#
    );
}

#[test]
fn cargo_solver_rust_version_accepts_native_manifest_whitespace() {
    let source = "registry+https://github.com/rust-lang/crates.io-index";
    let packages = json!([
        {"name": "dep", "version": "1.0.0", "source": source, "rust_version": " 1.60 "},
        {"name": "dep", "version": "1.1.0", "source": source, "rust_version": "1.80"}
    ]);
    let native = NativeRegistry::new(&packages);
    let manifest = "[workspace]\nresolver='3'\n[package]\nname='fixture-root'\nversion='0.1.0'\nedition='2021'\nrust-version=' 1.70 '\n[dependencies]\ndep='1'\n";
    let metadata = native.metadata_with_manifest(manifest).unwrap();
    let selected = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "dep")
        .unwrap();
    assert_eq!(selected["version"], "1.0.0");
    let answer = eval_prelude_source_to_repr(format!(r#"
{prelude}
root = dict(_cargo_manifest_package(toml_decode({manifest:?}), ""), source = "path+root", workspace_member = True)
answer = _cargo_resolve_manifest_graph([root] + json_decode({packages:?}), [{{"name": "fixture-root", "source": "path+root"}}], resolver = "3")
result = repr([(p["name"], p["version"]) for p in answer["selection"]["packages"]])
"#, prelude=all_prelude_source(), packages=packages.to_string())).unwrap();
    assert_eq!(answer, r#"[("dep", "1.0.0"), ("fixture-root", "0.1.0")]"#);
}
