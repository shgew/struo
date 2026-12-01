use super::*;
use serde_json::json;

#[test]
fn cargo_solver_matches_native_workspace_and_external_path_unlock_boundaries() {
    let source = "registry+https://github.com/rust-lang/crates.io-index";
    let packages = json!([
        {"name": "common", "version": "1.9.0", "source": source},
        {"name": "common", "version": "1.2.0", "source": source, "features": {"compat": []}},
        {"name": "added", "version": "1.0.0", "source": source}
    ]);
    for member in [false, true] {
        for kind in ["normal", "optional", "dev"] {
            let native = NativeRegistry::new(&packages);
            let root = native.root.path();
            for name in ["middle", "carrier"] {
                std::fs::create_dir_all(root.join(name).join("src")).unwrap();
                std::fs::write(root.join(name).join("src/lib.rs"), "").unwrap();
            }
            let workspace = if member {
                "members=['carrier']\nexclude=['middle']"
            } else {
                "exclude=['middle','carrier']"
            };
            let manifest = format!(
                "[workspace]\nresolver='2'\n{workspace}\n[package]\nname='fixture-root'\nversion='0.1.0'\nedition='2021'\n[dependencies]\nmiddle={{path='middle'}}\n"
            );
            std::fs::write(root.join("Cargo.toml"), format!("{manifest}common='1'\n")).unwrap();
            std::fs::write(root.join("middle/Cargo.toml"),
                "[package]\nname='middle'\nversion='1.0.0'\nedition='2021'\n[dependencies]\ncarrier={path='../carrier'}\n").unwrap();
            let carrier = "[package]\nname='carrier'\nversion='1.0.0'\nedition='2021'\n";
            std::fs::write(root.join("carrier/Cargo.toml"), carrier).unwrap();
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
            std::fs::write(
                root.join("Cargo.toml"),
                format!("{manifest}common={{version='1',features=['compat']}}\n"),
            )
            .unwrap();
            let added = match kind {
                "optional" => "[dependencies]\nadded={version='1',optional=true}\n",
                "dev" => "[dev-dependencies]\nadded='1'\n",
                _ => "[dependencies]\nadded='1'\n",
            };
            std::fs::write(root.join("carrier/Cargo.toml"), format!("{carrier}{added}")).unwrap();
            let unlocked = member || kind == "normal";
            let output = metadata();
            assert_eq!(
                output.status.success(),
                unlocked,
                "member={member} kind={kind}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let result = solve(&format!(
                r#"
s = {source:?}
common = {{"name": "common", "req": "1", "source": s, "features": ["compat"]}}
carrier = {{"name": "carrier", "version": "1.0.0", "source": "path+carrier", "workspace_member": {member}, "dependencies": [{{"name": "added", "req": "1", "source": s, "optional": {optional}, "kind": {kind:?}}}]}}
middle = {{"name": "middle", "version": "1.0.0", "source": "path+middle", "dependencies": [{{"name": "carrier", "source": "path+carrier"}}]}}
root = {{"name": "fixture-root", "version": "0.1.0", "source": "path+root", "workspace_member": True, "dependencies": [common, {{"name": "middle", "source": "path+middle"}}]}}
locals = [root, middle, carrier]
locked = [{{"name": "common", "version": "1.9.0", "source": s}}]
packages = json_decode({packages:?})
before = repr((locals, locked, packages))
answers = [_cargo_resolve_versions([common], packages, locked = locked, local_packages = values, activate_features = True) for values in [locals, list(reversed(locals))]]
result = repr((answers[0]["status"], answers[0] == answers[1], before == repr((locals, locked, packages))))
"#,
                packages = packages.to_string(),
                member = if member { "True" } else { "False" },
                optional = if kind == "optional" { "True" } else { "False" }
            ));
            assert_eq!(
                result,
                format!(
                    "({:?}, True, True)",
                    if unlocked { "resolved" } else { "conflict" }
                )
            );
        }
    }
}

#[test]
fn cargo_solver_scans_unselected_members_but_skips_disabled_development_edges() {
    let result = solve(
        r#"
s = "registry+fixture"
common = {"name": "common", "req": "1", "source": s, "features": ["compat"]}
packages = [{"name": "common", "version": "1.9.0", "source": s}, {"name": "common", "version": "1.2.0", "source": s, "features": {"compat": []}}, {"name": "added", "version": "1.0.0", "source": s}]
locked = [packages[0]]
root = {"name": "root", "version": "1.0.0", "source": "path+root", "workspace_member": True, "dependencies": [common]}
other = {"name": "other", "version": "1.0.0", "source": "path+other", "workspace_member": True, "dependencies": [{"name": "added", "source": s, "kind": "dev"}]}
answers = [_cargo_resolve_versions([common], packages, locked = locked, local_packages = [root, other], dev_deps = dev, activate_features = True) for dev in [False, True]]
limited = _cargo_resolve_versions([common], packages, locked = locked, local_packages = [root, dict(other, dependencies = [dict(other["dependencies"][0], req = "1" * 10000)])], max_work = 1000, activate_features = True)
result = repr(([answer["status"] for answer in answers], limited["status"]))
"#,
    );
    assert_eq!(result, r#"(["conflict", "resolved"], "limit")"#);
}

#[test]
fn cargo_solver_binds_native_sourceless_locks_before_preserving_parent_edges() {
    let source = "registry+https://github.com/rust-lang/crates.io-index";
    let packages = json!([
        {"name": "common", "version": "1.0.0", "source": source},
        {"name": "common", "version": "2.0.0", "source": source},
        {"name": "right", "version": "1.0.0", "source": source,
            "dependencies": [{"name": "common", "req": "1", "source": source}]}
    ]);
    let native = NativeRegistry::new(&packages);
    let older = native.root.path().join("vendor/common-1.0.0");
    let held = native.root.path().join("held-common");
    std::fs::rename(&older, &held).unwrap();
    let common = json!({"name": "common", "req": "*", "source": source});
    native.resolve(&json!([common])).unwrap();
    std::fs::rename(&held, &older).unwrap();
    native
        .resolve(&json!([common, {"name": "right", "req": "1", "source": source}]))
        .unwrap();
    let previous = std::fs::read_to_string(native.root.path().join("Cargo.lock")).unwrap();
    let current = native.resolve(&json!([common])).unwrap();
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
locked = _cargo_lock_packages(toml_decode({previous:?}))
before = repr(locked)
answer = _cargo_resolve_versions([{{"name": "fixture-root", "source": "path+root"}}], json_decode({packages:?}) + [root], locked = locked, local_packages = [root])
result = repr((answer["status"], [p["version"] for p in answer.get("packages", []) if p["name"] == "common"], before == repr(locked)))
"#, prelude=all_prelude_source(), packages=packages.to_string())).unwrap();
    assert_eq!(result, r#"("resolved", ["2.0.0"], True)"#);
}

#[test]
fn cargo_solver_disambiguates_local_versions_and_discards_removed_path_edges() {
    let result = solve(
        r#"
s = "registry+fixture"
common = [{"name": "common", "version": v, "source": s} for v in ["1.0.0", "2.0.0"]]
first = {"name": "local", "version": "1.0.0", "source": "path+one", "dependencies": [{"name": "common", "source": s}]}
second = {"name": "local", "version": "2.0.0", "source": "path+two", "dependencies": [{"name": "common", "req": "1", "source": s}]}
root = {"name": "root", "version": "1.0.0", "source": "path+root", "workspace_member": True, "dependencies": [{"name": "local", "req": "1", "source": "path+one"}, {"name": "local", "req": "2", "source": "path+two"}]}
for_ids = [
    {"id": "root", "name": "root", "version": "1.0.0", "source": "", "dependencies": ["one", "two", "removed"]},
    {"id": "one", "name": "local", "version": "1.0.0", "source": "", "dependencies": ["common2"]},
    {"id": "two", "name": "local", "version": "2.0.0", "source": "", "dependencies": ["common1"]},
    {"id": "removed", "name": "removed", "version": "1.0.0", "source": ""},
] + [dict(p, id = "common" + p["version"][0]) for p in common]
identities = {p["id"]: [p["name"], p["version"], p["source"]] for p in for_ids}
for_tuples = [dict(p, dependencies = [identities[d] for d in p.get("dependencies", [])]) for p in for_ids]
before = repr((for_ids, for_tuples, root, first, second))
answers = [_cargo_resolve_versions([{"name": "root", "source": "path+root"}], common + [root, first, second], locked = locks, local_packages = locals) for locks in [for_ids, for_tuples] for locals in [[root, first, second], [second, first, root]]]
result = repr((all([answer == answers[0] for answer in answers]), answers[0]["status"], [(p["version"], p["dependencies"]) for p in answers[0].get("packages", []) if p["name"] == "local"], before == repr((for_ids, for_tuples, root, first, second))))
"#,
    );
    assert_eq!(
        result,
        r#"(True, "resolved", [("1.0.0", [["common", "2.0.0", "registry+fixture"]]), ("2.0.0", [["common", "1.0.0", "registry+fixture"]])], True)"#
    );
}
