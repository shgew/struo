use super::*;
use serde_json::json;

#[test]
#[allow(clippy::too_many_lines)]
fn cargo_local_independent_workspace_inheritance_matches_native() {
    for (ownership, manifest) in [
        ("own", "Cargo.toml"),
        ("ancestor", "app/Cargo.toml"),
        ("explicit", "app/Cargo.toml"),
    ] {
        let root = TempDir::new().unwrap();
        let owner = if ownership == "own" {
            "dep"
        } else {
            "dependency-workspace"
        };
        let dependency = if ownership == "explicit" {
            "dep"
        } else if ownership == "ancestor" {
            "dependency-workspace/dep"
        } else {
            "dep"
        };
        let workspace = if ownership == "explicit" {
            "workspace='../dependency-workspace'\n"
        } else {
            ""
        };
        let inherited = "[workspace.package]\nversion='2.0.0'\nedition='2021'\n";
        let mut files = vec![
            ("Cargo.toml".to_owned(), "[workspace]\nmembers=['app']\nexclude=['dep','dependency-workspace']\nresolver='2'\n[workspace.package]\nversion='9.0.0'\nedition='2018'\n".to_owned()),
            ("app/Cargo.toml".to_owned(), format!("[package]\nname='app'\nversion.workspace=true\nedition.workspace=true\n[dependencies]\ndep={{path='../{dependency}',version='2'}}\n")),
            ("app/src/lib.rs".to_owned(), "pub fn value() -> u8 { dep::value() }".to_owned()),
            (format!("{dependency}/Cargo.toml"), format!("[package]\nname='dep'\nversion.workspace=true\nedition.workspace=true\n{workspace}")),
            (format!("{dependency}/src/lib.rs"), "pub fn value() -> u8 { 42 }".to_owned()),
            ("struo.toml".to_owned(), format!("[[target]]\nname='cargo'\nkind='cargo_workspace'\nsrcs=['**/Cargo.toml','Cargo.lock']\n[target.attrs]\nmanifest='{manifest}'\n")),
        ];
        if ownership == "own" {
            files[3].1.push_str("[workspace]\n");
            files[3].1.push_str(inherited);
        } else {
            let members = if ownership == "explicit" {
                "../dep"
            } else {
                "dep"
            };
            files.push((
                format!("{owner}/Cargo.toml"),
                format!("[workspace]\nmembers=['{members}']\n{inherited}"),
            ));
        }
        for (path, text) in files {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let native = Command::new("cargo")
            .args([
                "metadata",
                "--offline",
                "--format-version",
                "1",
                "--manifest-path",
                manifest,
            ])
            .current_dir(root.path())
            .env("CARGO_HOME", root.path().join("home"))
            .output()
            .unwrap();
        assert!(
            native.status.success(),
            "{ownership}: {}",
            String::from_utf8_lossy(&native.stderr)
        );
        let native: serde_json::Value = serde_json::from_slice(&native.stdout).unwrap();
        let graph = struo_frontend::load_graph_workspace(root.path())
            .unwrap_or_else(|error| panic!("{ownership}: {error:#}"));
        assert!(
            graph.iter().all(|target| target.diagnostics.is_empty()),
            "{ownership}: {graph:#?}"
        );
        for package in native["packages"].as_array().unwrap() {
            let name =
                struo_frontend::AttrValue::String(package["name"].as_str().unwrap().to_owned());
            let target = graph
                .iter()
                .find(|target| {
                    target.attrs.get("package_name") == Some(&name)
                        || target.attrs.get("cargo_package") == Some(&name)
                })
                .unwrap_or_else(|| panic!("{ownership}: missing {}: {graph:#?}", package["name"]));
            assert_eq!(
                target.attrs.get("edition"),
                Some(&struo_frontend::AttrValue::String(
                    package["edition"].as_str().unwrap().to_owned()
                )),
                "{ownership}: edition"
            );
            let Some(struo_frontend::AttrValue::Map(environment)) = target.attrs.get("rustc_env")
            else {
                panic!("missing package environment: {target:#?}")
            };
            assert_eq!(
                environment.get("CARGO_PKG_VERSION"),
                Some(&struo_frontend::AttrValue::String(
                    package["version"].as_str().unwrap().to_owned()
                )),
                "{ownership}: version"
            );
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn cargo_local_discovery_matches_native_members_defaults_and_layout() {
    let root = TempDir::new().unwrap();
    let manifest = "[package]\nname='app'\nversion='1.0.0'\nedition='2021'\nautolib=false\n[[bin]]\nname='renamed'\npath='./src/main.rs'\n[workspace]\nmembers=['./extra/../extra']\nexclude=['excluded/../excluded']\ndefault-members=['extra/../extra']\n[dependencies]\nleaf={path='leaf'}\nalias={package='excluded',path='excluded'}\n";
    for (path, contents) in [
        ("Cargo.toml", manifest),
        ("src/lib.rs", ""),
        ("src/main.rs", "fn main() {}"),
        ("src/bin/tool/main.rs", "fn main() {}"),
        ("examples/example.rs", "fn main() {}"),
        ("tests/integration.rs", ""),
        (
            "extra/Cargo.toml",
            "[package]\nname='extra'\nversion='1.0.0'\nedition='2021'\n",
        ),
        ("extra/src/lib.rs", ""),
        (
            "leaf/Cargo.toml",
            "[package]\nname='leaf'\nversion='1.0.0'\nedition='2021'\n[lib]\nname='leaf_library'\n",
        ),
        ("leaf/src/lib.rs", ""),
        (
            "excluded/Cargo.toml",
            "[package]\nname='excluded'\nversion='1.0.0'\nedition='2021'\n",
        ),
        ("excluded/src/lib.rs", ""),
    ] {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    let output = Command::new("cargo")
        .args(["metadata", "--offline", "--format-version", "1"])
        .current_dir(root.path())
        .env("CARGO_HOME", root.path().join("home"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let native: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let native_members = |key: &str| {
        let mut names = native[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| {
                native["packages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|p| p["id"] == *id)
                    .unwrap()["name"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    let answer: serde_json::Value = serde_json::from_str(&with_active_store(store_for(root.path(), ""), || eval_prelude_source_to_repr(format!(r#"
{prelude}
ctx = {{"label": {{"id": "cargo", "name": "cargo", "package": ""}}, "attr": {{}}, "files": {{"Cargo.toml": {manifest:?}}}}}
rustc, _, triple = _rustc_toolchain("")
metadata = _cargo_local_metadata(ctx, "Cargo.toml", rustc, triple)["metadata"]
names = {{p["id"]: p["name"] for p in metadata["packages"]}}
result = _json_encode({{"members": sorted([names[id] for id in metadata["workspace_members"]]), "defaults": sorted([names[id] for id in metadata["workspace_default_members"]]), "app_dependencies": sorted([d["name"] for n in metadata["resolve"]["nodes"] if names[n["id"]] == "app" for d in n["deps"]]), "app_targets": [{{"name": t["name"], "kind": t["kind"], "test": t["test"]}} for p in metadata["packages"] if p["name"] == "app" for t in p["targets"]]}})
"#, prelude=all_prelude_source()))).1.unwrap()).unwrap();
    assert_eq!(
        answer["members"],
        json!(native_members("workspace_members"))
    );
    assert_eq!(
        answer["defaults"],
        json!(native_members("workspace_default_members"))
    );
    let mut expected = native["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "app")
        .unwrap()["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!({"name": t["name"], "kind": t["kind"], "test": t["test"]}))
        .collect::<Vec<_>>();
    expected.sort_by_key(serde_json::Value::to_string);
    let mut actual = answer["app_targets"].as_array().unwrap().clone();
    actual.sort_by_key(serde_json::Value::to_string);
    assert_eq!(actual, expected);
    let app_id = &native["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "app")
        .unwrap()["id"];
    let mut dependencies = native["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["id"] == *app_id)
        .unwrap()["deps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|dep| dep["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    dependencies.sort_unstable();
    assert_eq!(answer["app_dependencies"], json!(dependencies));
}

#[test]
fn cargo_local_dependency_features_and_inherited_resolver() {
    let root = TempDir::new().unwrap();
    for (path, text) in [
        ("Cargo.toml", "[package]\nname='app'\nversion='1.0.0'\nedition.workspace=true\n[workspace]\nmembers=['member']\nexclude=['dep']\n[workspace.package]\nedition='2021'\n[dependencies]\nmember={package='dep',path='dep',optional=true,features=['normal']}\n[build-dependencies]\nmember={package='dep',path='dep',features=['host']}\n"),
        ("src/lib.rs", ""),
        ("build.rs", "fn main() {}"),
        ("dep/Cargo.toml", "[package]\nname='dep'\nversion='1.0.0'\nedition='2021'\n[features]\nf=[]\nnormal=[]\nhost=[]\n"),
        ("dep/src/lib.rs", ""),
        ("member/Cargo.toml", "[package]\nname='member'\nversion='1.0.0'\n[features]\nf=[]\n"),
        ("member/src/lib.rs", ""),
    ] {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let native = Command::new("cargo")
        .args([
            "tree",
            "--offline",
            "--workspace",
            "--features",
            "member/f",
            "--format",
            "{p}|{f}",
        ])
        .current_dir(root.path())
        .env("CARGO_HOME", root.path().join("home"))
        .output()
        .unwrap();
    assert!(
        native.status.success(),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    let tree = String::from_utf8(native.stdout).unwrap();
    assert!(tree.contains("|f,normal"), "{tree}");
    assert!(tree.contains("|f,host"), "{tree}");
    let evaluate = |feature: &str| {
        with_active_store(store_for(root.path(), ""), || eval_prelude_source_to_repr(format!(r#"
{prelude}
ctx = {{"label": {{"id": "cargo", "name": "cargo", "package": ""}}, "attr": {{"features": [{feature:?}]}}, "files": {{}}}}
rustc, _, triple = _rustc_toolchain("")
answer = _cargo_local_metadata(ctx, "Cargo.toml", rustc, triple)
result = _json_encode({{context: {{p["name"]: n["features"] for p in answer[context]["packages"] for n in answer[context]["resolve"]["nodes"] if p["id"] == n["id"]}} for context in ["metadata", "host_metadata"]}})
"#, prelude=all_prelude_source()))).1
    };
    let answer: serde_json::Value = serde_json::from_str(&evaluate("member/f").unwrap()).unwrap();
    assert_eq!(answer["metadata"]["dep"], json!(["f", "normal"]));
    assert_eq!(answer["host_metadata"]["dep"], json!(["f", "host"]));
    assert_eq!(answer["metadata"]["member"], json!(["f"]));
    let native = Command::new("cargo")
        .args([
            "metadata",
            "--offline",
            "--format-version",
            "1",
            "--features",
            "typo",
        ])
        .current_dir(root.path())
        .output()
        .unwrap();
    assert!(!native.status.success());
    assert!(evaluate("typo").unwrap_err().contains("typo"));
}

#[test]
fn cargo_local_membership_and_ignored_dependency_dev_manifests() {
    for (workspace, owner) in [
        ("", ""),
        ("[workspace]\nexclude=['vendor']\n", ""),
        ("[workspace]\nexclude=['./vendor']\n", ""),
        ("[workspace]\nexclude=['vendor']\n", "project"),
    ] {
        let root = TempDir::new().unwrap();
        let project = root.path().join(owner);
        for (path, text) in [
            ("Cargo.toml", format!("[package]\nname='app'\nversion='1.0.0'\nedition='2021'\n[dependencies]\ndep={{path='vendor/dep',features=['f']}}\n{workspace}")),
            ("src/lib.rs", String::new()),
            ("vendor/dep/Cargo.toml", "[package]\nname='dep'\nversion='1.0.0'\n[features]\nf=['missing/f']\n[dev-dependencies]\nmissing={path='../missing'}\n".into()),
            ("vendor/dep/src/lib.rs", String::new()),
        ] {
            let path = project.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let native = Command::new("cargo")
            .args(["metadata", "--offline", "--format-version", "1"])
            .current_dir(&project)
            .env("CARGO_HOME", root.path().join("home"))
            .output()
            .unwrap();
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        let native: serde_json::Value = serde_json::from_slice(&native.stdout).unwrap();
        assert_eq!(native["workspace_members"].as_array().unwrap().len(), 1);
        let manifest = if owner.is_empty() {
            "Cargo.toml".to_owned()
        } else {
            format!("{owner}/Cargo.toml")
        };
        let answer = with_active_store(store_for(root.path(), owner), || eval_prelude_source_to_repr(format!(r#"
{prelude}
ctx = {{"label": {{"id": "cargo", "package": {owner:?}}}, "attr": {{}}, "files": {{}}}}
local = _cargo_local_packages(ctx, {manifest:?})
rustc, _, triple = _rustc_toolchain("")
_cargo_local_metadata(ctx, {manifest:?}, rustc, triple)
result = _json_encode({{"members": sorted([p["name"] for p in local["packages"] if p["workspace_member"]]), "packages": sorted([p["name"] for p in local["packages"]])}})
"#, prelude=all_prelude_source()))).1.unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&answer).unwrap(),
            json!({"members": ["app"], "packages": ["app", "dep"]})
        );
    }
}

#[test]
fn cargo_local_missing_literal_members_are_errors() {
    for field in ["members", "default-members"] {
        let root = TempDir::new().unwrap();
        std::fs::write(
            root.path().join("Cargo.toml"),
            format!("[workspace]\n{field}=['missing']\n"),
        )
        .unwrap();
        let native = Command::new("cargo")
            .args(["metadata", "--offline", "--format-version", "1"])
            .current_dir(root.path())
            .output()
            .unwrap();
        assert!(!native.status.success());
        let answer = with_active_store(store_for(root.path(), ""), || {
            eval_prelude_source_to_repr(format!(
                r#"
{prelude}
ctx = {{"label": {{"id": "cargo", "package": ""}}, "files": {{}}}}
result = repr(_cargo_local_packages(ctx, "Cargo.toml"))
"#,
                prelude = all_prelude_source()
            ))
        })
        .1;
        assert!(answer.unwrap_err().contains("missing"));
    }
}

#[test]
fn cargo_local_target_source_claims_match_native_path_equality() {
    let root = TempDir::new().unwrap();
    std::fs::create_dir(root.path().join("src")).unwrap();
    std::fs::write(root.path().join("src/main.rs"), "fn main() {}").unwrap();
    for path in [
        root.path().join("src/main.rs").to_str().unwrap(),
        "src/../src/main.rs",
    ] {
        let manifest = format!("[package]\nname='app'\nversion='1.0.0'\nedition='2021'\n[[bin]]\nname='renamed'\npath='{path}'\n");
        std::fs::write(root.path().join("Cargo.toml"), &manifest).unwrap();
        let native = Command::new("cargo")
            .args(["metadata", "--offline", "--format-version", "1"])
            .current_dir(root.path())
            .output()
            .unwrap();
        assert!(native.status.success());
        let native: serde_json::Value = serde_json::from_slice(&native.stdout).unwrap();
        let mut expected = native["packages"][0]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        expected.sort_unstable();
        let answer = with_active_store(store_for(root.path(), ""), || eval_prelude_source_to_repr(format!(r#"
{prelude}
document = toml_decode({manifest:?})
package = _cargo_manifest_package(document, {root:?})
result = _json_encode(sorted([t["name"] for t in _cargo_manifest_targets(package, document, ["src/main.rs"])]))
"#, prelude=all_prelude_source(), root=root.path().to_str().unwrap()))).1.unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&answer).unwrap(),
            json!(expected),
            "{path}"
        );
    }
}
