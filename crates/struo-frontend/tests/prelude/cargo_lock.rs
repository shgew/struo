use super::*;

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

fn eval_lock(lock: &str, expression: &str) -> std::result::Result<String, String> {
    eval_prelude_source_to_repr(format!(
        "{}\nlock = toml_decode({lock:?})\nresult = repr({expression})\n",
        all_prelude_source()
    ))
}

fn v4_lock() -> String {
    format!(
        r#"version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = [
 "backend",
 "itoa 0.4.8",
 "itoa 1.0.14",
]

[[package]]
name = "backend"
version = "0.2.0"
source = "git+https://github.com/example/backend?branch=main#0123456789abcdef0123456789abcdef01234567"
dependencies = ["itoa 1.0.14"]

[[package]]
name = "itoa"
version = "0.4.8"
source = "{CRATES_IO}"
checksum = "b71991ff56294aa922b450139ee08b3bfc70982c6b2c7562771375cf73542dd4"

[[package]]
name = "itoa"
version = "1.0.14"
source = "sparse+https://index.crates.io/"
checksum = "d75a2a4b1b190afb6f5425f10f6a8f959d2ea0b9c2b1d79553551850539e4674"
"#
    )
}

#[test]
fn cargo_lock_resolves_v4_short_dependency_references_to_exact_packages() {
    let result = eval_lock(
        &v4_lock(),
        "[(p[\"id\"], p[\"dependencies\"]) for p in _cargo_lock_packages(lock)]",
    )
    .unwrap();
    assert_eq!(
        result,
        r#"[("app-0.1.0", ["backend-0.2.0", "itoa-0.4.8", "itoa-1.0.14"]), ("backend-0.2.0", ["itoa-1.0.14"]), ("itoa-0.4.8", []), ("itoa-1.0.14", [])]"#
    );
}

#[test]
fn cargo_lock_fetches_registry_crates_by_checksum_and_git_by_commit() {
    let result = eval_lock(
        &v4_lock(),
        "{p[\"id\"]: _cargo_lock_fetch(p) for p in _cargo_lock_packages(lock)}",
    )
    .unwrap();
    // Workspace and path packages are sources already; nothing to fetch.
    assert!(result.contains(r#""app-0.1.0": None"#), "{result}");
    assert!(
        result.contains(
            r#""itoa-1.0.14": {"kind": "download", "urls": ["https://static.crates.io/crates/itoa/1.0.14/download"], "integrity": {"sha256": "d75a2a4b1b190afb6f5425f10f6a8f959d2ea0b9c2b1d79553551850539e4674"}, "extract": "tar.gz", "strip_components": 1}"#
        ),
        "{result}"
    );
    assert!(
        result.contains(r#""itoa-0.4.8": {"kind": "download", "urls": ["https://static.crates.io/crates/itoa/0.4.8/download"]"#),
        "{result}"
    );
    assert!(
        result.contains(
            r#""backend-0.2.0": {"kind": "git", "url": "https://github.com/example/backend", "commit": "0123456789abcdef0123456789abcdef01234567", "submodules": True}"#
        ),
        "{result}"
    );
}

#[test]
fn cargo_lock_reads_v1_metadata_checksums_and_full_references() {
    let lock = format!(
        r#"[root]
name = "hello"
version = "0.0.0"
dependencies = ["itoa 1.0.14 ({CRATES_IO})"]

[[package]]
name = "itoa"
version = "1.0.14"
source = "{CRATES_IO}"

[metadata]
"checksum itoa 1.0.14 ({CRATES_IO})" = "d75a2a4b1b190afb6f5425f10f6a8f959d2ea0b9c2b1d79553551850539e4674"
"#
    );
    let result = eval_lock(
        &lock,
        "[(p[\"id\"], p[\"dependencies\"], p[\"checksum\"]) for p in _cargo_lock_packages(lock)]",
    )
    .unwrap();
    assert_eq!(
        result,
        r#"[("hello-0.0.0", ["itoa-1.0.14"], None), ("itoa-1.0.14", [], "d75a2a4b1b190afb6f5425f10f6a8f959d2ea0b9c2b1d79553551850539e4674")]"#
    );
}

#[test]
fn cargo_lock_matches_git_references_without_their_locked_commit() {
    // Cargo writes edges to git packages without the `#commit` fragment, and
    // version 4 percent-encodes query values.
    let lock = format!(
        r#"version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = [
 "gd 0.1.0 (git+https://example.com/gd?branch=feature%2Fx)",
 "gd 0.1.0 (git+https://example.com/gd?rev=9e62)",
 "log 0.4.0 (git+https://example.com/log)",
 "log 0.4.0 (registry+https://github.com/rust-lang/crates.io-index)",
]

[[package]]
name = "gd"
version = "0.1.0"
source = "git+https://example.com/gd?branch=feature%2Fx#1111111111111111111111111111111111111111"

[[package]]
name = "gd"
version = "0.1.0"
source = "git+https://example.com/gd?rev=9e62#9e62000000000000000000000000000000000000"

[[package]]
name = "log"
version = "0.4.0"
source = "git+https://example.com/log#89abcdef0123456789abcdef0123456789abcdef"

[[package]]
name = "log"
version = "0.4.0"
source = "{CRATES_IO}"
checksum = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
"#
    );
    let result = eval_lock(
        &lock,
        "[(p[\"id\"], p[\"dependencies\"]) for p in _cargo_lock_packages(lock) if p[\"name\"] == \"app\"]",
    )
    .unwrap();
    assert_eq!(
        result,
        r#"[("app-0.1.0", ["gd-0.1.0-5fb2bbc1b0ba940296d7e1b4a2b0173fa47c4af861682a4ab84e37be65a21e43", "gd-0.1.0-6df9a0a209f3473f2c1f0bcb2f6dbcbd5ad88c90065acaf7bf9f3a3c8f416ab0", "log-0.4.0-0d5aa5d1cccd87ea638408bc477517b42a88eae2cece6d7ec7cc222399d0d53a", "log-0.4.0-c19b7c6f923b580ac259164a89f2577984ad5ab09ee9d583b888f934adbbe8d0"])]"#
    );
}

#[test]
fn cargo_lock_does_not_merge_git_sources_with_similar_branch_names() {
    let lock = r#"version = 3
[[package]]
name = "app"
version = "0.1.0"
dependencies = [
 "gd 0.1.0 (git+https://example.com/gd?branch=a/b)",
 "gd 0.1.0 (git+https://example.com/gd?branch=a_b)",
]
[[package]]
name = "gd"
version = "0.1.0"
source = "git+https://example.com/gd?branch=a/b#1111111111111111111111111111111111111111"
[[package]]
name = "gd"
version = "0.1.0"
source = "git+https://example.com/gd?branch=a_b#1111111111111111111111111111111111111111"
"#;
    assert_eq!(
        eval_lock(
            lock,
            "[len(p[\"dependencies\"]) for p in _cargo_lock_packages(lock) if p[\"name\"] == \"app\"]",
        )
        .unwrap(),
        "[2]"
    );
}

#[test]
fn cargo_lock_reads_v1_git_references_to_the_default_branch() {
    let lock = r#"[[package]]
name = "app"
version = "0.1.0"
dependencies = ["bar 0.1.0 (git+https://example.com/bar)"]

[[package]]
name = "bar"
version = "0.1.0"
source = "git+https://example.com/bar?branch=master#0123456789abcdef0123456789abcdef01234567"
"#;
    let result = eval_lock(
        lock,
        "[p[\"dependencies\"] for p in _cargo_lock_packages(lock)]",
    )
    .unwrap();
    assert!(result.starts_with(r#"[["bar-0.1.0"]"#), "{result}");
}

#[test]
fn cargo_lock_prefers_the_path_package_for_a_sourceless_reference() {
    // A workspace member and a crates.io package with one name and version:
    // Cargo writes the member's edge without a source and resolves it to the
    // path package.
    let lock = format!(
        r#"version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = [
 "cfg-if 1.0.4",
 "cfg-if 1.0.4 ({CRATES_IO})",
]

[[package]]
name = "cfg-if"
version = "1.0.4"

[[package]]
name = "cfg-if"
version = "1.0.4"
source = "{CRATES_IO}"
checksum = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
"#
    );
    let result = eval_lock(
        &lock,
        "[(p[\"id\"], p[\"source\"], p[\"dependencies\"]) for p in _cargo_lock_packages(lock)]",
    )
    .unwrap();
    assert_eq!(
        result,
        r#"[("app-0.1.0", "", ["cfg-if-1.0.4-c19b7c6f923b580ac259164a89f2577984ad5ab09ee9d583b888f934adbbe8d0", "cfg-if-1.0.4-path"]), ("cfg-if-1.0.4-c19b7c6f923b580ac259164a89f2577984ad5ab09ee9d583b888f934adbbe8d0", "registry+https://github.com/rust-lang/crates.io-index", []), ("cfg-if-1.0.4-path", "", [])]"#
    );
}

#[test]
fn cargo_lock_follows_replace_to_the_package_cargo_builds() {
    let lock = format!(
        r#"version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = ["cfg-if 1.0.4 ({CRATES_IO})"]

[[package]]
name = "cfg-if"
version = "1.0.4"

[[package]]
name = "cfg-if"
version = "1.0.4"
source = "{CRATES_IO}"
checksum = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
replace = "cfg-if 1.0.4"
"#
    );
    let result = eval_lock(
        &lock,
        "[(p[\"id\"], p[\"dependencies\"], _cargo_lock_fetch(p)) for p in _cargo_lock_packages(lock)]",
    )
    .unwrap();
    // Nothing fetches the replaced registry crate; the edge goes to the path.
    assert_eq!(
        result,
        r#"[("app-0.1.0", ["cfg-if-1.0.4"], None), ("cfg-if-1.0.4", [], None)]"#
    );
}

#[test]
fn cargo_lock_rejects_entries_it_cannot_pin() {
    for (lock, expected) in [
        (
            "version = 5\n".to_string(),
            "unsupported Cargo.lock version `5`",
        ),
        (
            "version = 4\n[[package]]\nname = \"duplicate\"\nversion = \"1.0.0\"\n[[package]]\nname = \"duplicate\"\nversion = \"1.0.0\"\n".to_string(),
            "package `duplicate` 1.0.0 is specified twice",
        ),
        (
            format!("version = 4\n[[package]]\nname = \"itoa\"\nversion = \"1.0.14\"\nsource = \"{CRATES_IO}\"\n"),
            "has no checksum",
        ),
        (
            "version = 4\n[[package]]\nname = \"b\"\nversion = \"1.0.0\"\nsource = \"git+https://example.com/b?branch=main\"\n".to_string(),
            "no locked commit",
        ),
        (
            "version = 4\n[[package]]\nname = \"b\"\nversion = \"1.0.0\"\nsource = \"git+https://example.com/b#main\"\n".to_string(),
            "no locked commit",
        ),
        (
            "version = 4\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\ndependencies = [\"missing\"]\n".to_string(),
            "`missing` matches no package",
        ),
        (
            "version = 4\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\ndependencies = [\"b\"]\n[[package]]\nname = \"b\"\nversion = \"1.0.0\"\n[[package]]\nname = \"b\"\nversion = \"2.0.0\"\n".to_string(),
            "`b` matches 2 packages",
        ),
    ] {
        let error = eval_lock(
            &lock,
            "[_cargo_lock_fetch(p) for p in _cargo_lock_packages(lock)]",
        )
        .unwrap_err();
        assert!(error.contains(expected), "{expected}: {error}");
    }
}

#[test]
fn cargo_lock_leaves_alternate_registries_to_the_native_resolver() {
    let lock = "version = 4\n[[package]]\nname = \"internal\"\nversion = \"1.0.0\"\nsource = \"sparse+https://cargo.example.com/index/\"\nchecksum = \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"\n";
    // The download URL of an alternate registry lives in its index config,
    // which the lockfile does not carry.
    let result = eval_lock(
        lock,
        "[_cargo_lock_fetch(p) for p in _cargo_lock_packages(lock)]",
    )
    .unwrap();
    assert_eq!(result, "[None]");
}

#[cfg(unix)]
#[test]
fn cargo_lock_reads_native_workspace_and_git_resolution_without_changing_the_lock() {
    let workspace = TempDir::new().unwrap();
    let repository = workspace.path().join("repository");
    let project = workspace.path().join("project");
    for root in [&repository, &project.join("gd")] {
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"gd\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::write(root.join("src/lib.rs"), "pub fn value() -> u32 { 7 }\n").unwrap();
    }
    let run = |directory: &Path, program: &str, arguments: &[&str]| {
        let output = Command::new(program)
            .args(arguments)
            .current_dir(directory)
            .env("CARGO_HOME", workspace.path().join("cargo-home"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{program} {arguments:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    run(&repository, "git", &["init", "-q"]);
    run(&repository, "git", &["add", "."]);
    run(
        &repository,
        "git",
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-qm",
            "fixture",
        ],
    );
    run(&repository, "git", &["branch", "feature/x"]);
    run(&repository, "git", &["tag", "stable"]);
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/lib.rs"), "").unwrap();
    let url = format!("file://{}", repository.display());
    std::fs::write(
        project.join("Cargo.toml"),
        format!(
            r#"[workspace]
members = ["gd"]
resolver = "2"
[package]
name = "app"
version = "0.1.0"
edition = "2021"
[dependencies]
local = {{ package = "gd", path = "gd" }}
branch = {{ package = "gd", git = "{url}", branch = "feature/x" }}
tag = {{ package = "gd", git = "{url}", tag = "stable" }}
"#
        ),
    )
    .unwrap();
    run(&project, "cargo", &["generate-lockfile"]);
    let lock = std::fs::read_to_string(project.join("Cargo.lock")).unwrap();
    run(
        &project,
        "cargo",
        &["metadata", "--format-version", "1", "--locked", "--offline"],
    );
    assert_eq!(
        eval_lock(
            &lock,
            "[(p[\"name\"], len(p[\"dependencies\"]), _cargo_lock_fetch(p) != None) for p in _cargo_lock_packages(lock)]",
        )
        .unwrap(),
        r#"[("app", 3, False), ("gd", 0, True), ("gd", 0, True), ("gd", 0, False)]"#
    );
    let encoded: String = serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\nlock = toml_decode({lock:?})\nresult = _json_encode(_cargo_lock_encode(_cargo_lock_packages(lock)))\n",
            all_prelude_source()
        ))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(project.join("Cargo.lock"), &encoded).unwrap();
    run(
        &project,
        "cargo",
        &["metadata", "--format-version", "1", "--locked", "--offline"],
    );
    assert_eq!(
        std::fs::read_to_string(project.join("Cargo.lock")).unwrap(),
        encoded
    );
}

#[test]
fn cargo_lock_encoder_preserves_accepted_bytes_and_updates_exact_edges() {
    let input = "# hand-kept comment\n".to_string() + &v4_lock();
    let result = eval_lock(
        &input,
        &format!(
            "_cargo_lock_encode(_cargo_lock_packages(lock), previous = {input:?}) == {input:?}"
        ),
    )
    .unwrap();
    assert_eq!(result, "True");
    let encoded: String = serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\npackages = _cargo_lock_packages(toml_decode({input:?}))\npackages[0][\"dependencies\"] = [\"itoa-0.4.8\"]\nresult = _json_encode(_cargo_lock_encode(packages, previous = {input:?}))\n",
            all_prelude_source()
        ))
        .unwrap(),
    )
    .unwrap();
    let document: toml::Value = toml::from_str(&encoded).unwrap();
    assert_eq!(document["version"].as_integer(), Some(4));
    assert_eq!(
        document["package"][0]["dependencies"].as_array().unwrap(),
        &[toml::Value::String("itoa 0.4.8".into())]
    );
    assert_eq!(
        eval_lock(&encoded, "_cargo_lock_packages(lock)[0][\"dependencies\"]").unwrap(),
        r#"["itoa-0.4.8"]"#
    );
}

fn rewrite_lock(input: &str, retain_replacements: bool) -> String {
    let options = if retain_replacements {
        ", retain_replacements = True"
    } else {
        ""
    };
    serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\nlock = toml_decode({input:?})\npackages = _cargo_lock_packages(lock{options})\npackages[0][\"version\"] = \"0.2.0\"\nresult = _json_encode(_cargo_lock_encode(packages, previous = {input:?}))\n",
            all_prelude_source()
        ))
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn cargo_lock_writer_retains_replaced_nodes_and_unredirected_edges() {
    let input = format!(
        "version = 4\n[[package]]\nname = 'app'\nversion = '0.1.0'\ndependencies = ['foo 1.0.0 ({CRATES_IO})']\n[[package]]\nname = 'foo'\nversion = '1.0.0'\n[[package]]\nname = 'foo'\nversion = '1.0.0'\nsource = '{CRATES_IO}'\nchecksum = '{}'\nreplace = 'foo 1.0.0'\n",
        "a".repeat(64)
    );
    let encoded = rewrite_lock(&input, true);
    let lock: toml::Value = toml::from_str(&encoded).unwrap();
    let packages = lock["package"].as_array().unwrap();
    assert_eq!(packages.len(), 3);
    assert_eq!(
        packages[0]["dependencies"][0].as_str(),
        Some(format!("foo 1.0.0 ({CRATES_IO})").as_str())
    );
    assert_eq!(packages[2]["replace"].as_str(), Some("foo 1.0.0"));
    assert!(packages[2].get("dependencies").is_none());
}

#[test]
fn cargo_lock_writer_keeps_unversioned_v2_short_references_without_checksums() {
    let input = "[[package]]\nname = 'app'\nversion = '0.1.0'\ndependencies = ['foo']\n[[package]]\nname = 'foo'\nversion = '1.0.0'\nsource = 'git+https://example.com/foo?branch=master#1111111111111111111111111111111111111111'\n";
    let encoded = rewrite_lock(input, false);
    let lock: toml::Value = toml::from_str(&encoded).unwrap();
    assert_eq!(lock["package"][0]["dependencies"][0].as_str(), Some("foo"));
    assert!(lock.get("metadata").is_none());
}

#[test]
fn cargo_lock_writer_uses_legacy_git_checksum_reference_and_none_value() {
    let input = "[[package]]\nname = 'foo'\nversion = '1.0.0'\nsource = 'git+https://example.com/foo?branch=master#1111111111111111111111111111111111111111'\n[metadata]\n'checksum foo 1.0.0 (git+https://example.com/foo)' = '<none>'\n\n";
    let encoded = rewrite_lock(input, false);
    let lock: toml::Value = toml::from_str(&encoded).unwrap();
    assert_eq!(
        lock["metadata"]["checksum foo 0.2.0 (git+https://example.com/foo)"].as_str(),
        Some("<none>")
    );
    assert_eq!(
        eval_lock(input, "_cargo_lock_packages(lock)[0][\"checksum\"]").unwrap(),
        "None"
    );
    let with_checksum = input.replace("<none>", &"a".repeat(64));
    assert_eq!(
        eval_lock(
            &with_checksum,
            "_cargo_lock_packages(lock)[0][\"checksum\"]"
        )
        .unwrap(),
        format!("\"{}\"", "a".repeat(64))
    );
}

#[test]
fn cargo_lock_writer_escapes_toml_delete_control_in_metadata_keys_and_values() {
    let input = "version = 4\n[[package]]\nname = 'app'\nversion = '0.1.0'\n[metadata]\n\"key\\u007f\" = \"value\\u007f\"\n";
    let encoded = rewrite_lock(input, false);
    let lock: toml::Value = toml::from_str(&encoded).unwrap();
    assert_eq!(lock["metadata"]["key\u{7f}"].as_str(), Some("value\u{7f}"));
}

#[test]
fn cargo_lock_writer_refuses_two_precise_commits_of_one_git_reference() {
    let error = eval_prelude_source_to_repr(format!(
        "{}\npackages = [{{\"id\": str(i), \"name\": \"foo\", \"version\": \"1.0.0\", \"source\": \"git+https://example.com/foo#\" + str(i) * 40, \"dependencies\": []}} for i in [1, 2]]\nresult = _cargo_lock_encode(packages)\n",
        all_prelude_source()
    ))
    .unwrap_err();
    assert!(error.contains("ambiguous Cargo.lock source"), "{error}");
}

#[test]
fn cargo_lock_invalidates_checksums_from_a_mixed_legacy_modern_merge() {
    let input = format!(
        "version = 4\n[[package]]\nname = 'foo'\nversion = '1.0.0'\nsource = '{CRATES_IO}'\nchecksum = '{}'\n[metadata]\n'checksum missing 2.0.0 ({CRATES_IO})' = '{}'\n",
        "a".repeat(64),
        "b".repeat(64)
    );
    assert_eq!(
        eval_lock(&input, "_cargo_lock_packages(lock)[0][\"checksum\"]").unwrap(),
        "None"
    );
    let error = eval_lock(
        &input,
        &format!("_cargo_lock_encode(_cargo_lock_packages(lock), previous = {input:?})"),
    )
    .unwrap_err();
    assert!(error.contains("requires a sha256 checksum"), "{error}");
}

#[test]
fn cargo_lock_refuses_versionless_ambiguity_before_path_preference() {
    let input = "version = 4\n[[package]]\nname = 'app'\nversion = '1.0.0'\ndependencies = ['foo']\n[[package]]\nname = 'foo'\nversion = '1.0.0'\n[[package]]\nname = 'foo'\nversion = '2.0.0'\nsource = 'git+https://example.com/foo#1111111111111111111111111111111111111111'\n";
    let error = eval_lock(input, "_cargo_lock_packages(lock)").unwrap_err();
    assert!(error.contains("ambiguous versions"), "{error}");
}

#[test]
fn cargo_lock_writer_does_not_reuse_invalidated_git_checksums() {
    let input = format!(
        "version = 4\n[[package]]\nname = 'foo'\nversion = '1.0.0'\nsource = 'git+https://example.com/foo#1111111111111111111111111111111111111111'\nchecksum = '{}'\n[metadata]\n'checksum missing 1.0.0 (git+https://example.com/missing)' = '<none>'\n",
        "a".repeat(64)
    );
    let encoded: String = serde_json::from_str(&eval_prelude_source_to_repr(format!(
        "{}\nresult = _json_encode(_cargo_lock_encode(_cargo_lock_packages(toml_decode({input:?})), previous = {input:?}))\n",
        all_prelude_source()
    )).unwrap()).unwrap();
    let lock: toml::Value = toml::from_str(&encoded).unwrap();
    assert!(lock["package"][0].get("checksum").is_none());
    assert!(lock.get("metadata").is_none());
}

#[test]
fn cargo_lock_writer_preserves_v1_format_when_reducing_to_one_path_package() {
    let input = "[[package]]\nname = 'app'\nversion = '1.0.0'\n[[package]]\nname = 'other'\nversion = '1.0.0'\n\n";
    let result = eval_lock(input, &format!("_cargo_lock_format(toml_decode(_cargo_lock_encode(_cargo_lock_packages(lock)[:1], previous = {input:?})), _cargo_lock_encode(_cargo_lock_packages(lock)[:1], previous = {input:?}))")).unwrap();
    assert_eq!(result, "1");
}

#[test]
fn cargo_lock_writer_encodes_git_queries_in_packages_dependencies_and_replacements() {
    let encoded: String = serde_json::from_str(&eval_prelude_source_to_repr(format!(
        "{}\npackages = [{{\"id\": \"app\", \"name\": \"app\", \"version\": \"0.1.0\", \"source\": \"\", \"dependencies\": [\"old\"]}}, {{\"id\": \"old\", \"name\": \"foo\", \"version\": \"1.0.0\", \"source\": \"git+https://example.com/repo?branch=feature/x%2By z#\" + \"1\" * 40, \"dependencies\": [], \"replace\": \"new\"}}, {{\"id\": \"new\", \"name\": \"foo\", \"version\": \"1.0.0\", \"source\": \"git+https://example.com/repo?ref=other/path&unused=x#\" + \"2\" * 40, \"dependencies\": []}}]\nresult = _json_encode(_cargo_lock_encode(packages))\n", all_prelude_source()
    )).unwrap()).unwrap();
    let lock: toml::Value = toml::from_str(&encoded).unwrap();
    let first = "git+https://example.com/repo?branch=feature%2Fx%2By+z";
    let second = "git+https://example.com/repo?branch=other%2Fpath";
    assert_eq!(
        lock["package"][0]["dependencies"][0].as_str(),
        Some(format!("foo 1.0.0 ({first})").as_str())
    );
    let old = lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p.get("replace").is_some())
        .unwrap();
    assert_eq!(
        old["source"].as_str(),
        Some(format!("{first}#{}", "1".repeat(40)).as_str())
    );
    assert_eq!(
        old["replace"].as_str(),
        Some(format!("foo 1.0.0 ({second})").as_str())
    );
    let roundtrip: String = serde_json::from_str(&eval_prelude_source_to_repr(format!(
        "{}\nresult = _json_encode(_cargo_lock_encode(_cargo_lock_packages(toml_decode({encoded:?}), retain_replacements = True)))\n", all_prelude_source()
    )).unwrap()).unwrap();
    assert_eq!(roundtrip, encoded);
}

#[test]
fn cargo_lock_writer_matches_native_lossy_git_query_decoding() {
    let encoded: String = serde_json::from_str(&eval_prelude_source_to_repr(format!(
        "{}\npackages = [{{\"id\": str(i), \"name\": \"foo\" + str(i), \"version\": \"1.0.0\", \"source\": \"git+https://example.com/repo?\" + query + \"#\" + \"1\" * 40, \"dependencies\": []}} for i, query in enumerate([\"unused=%FF&branch=main\", \"branch=%FF\"])]\nresult = _json_encode(_cargo_lock_encode(packages))\n", all_prelude_source()
    )).unwrap()).unwrap();
    let lock: toml::Value = toml::from_str(&encoded).unwrap();
    assert_eq!(
        lock["package"][0]["source"].as_str(),
        Some(
            format!(
                "git+https://example.com/repo?branch=main#{}",
                "1".repeat(40)
            )
            .as_str()
        )
    );
    assert_eq!(
        lock["package"][1]["source"].as_str(),
        Some(
            format!(
                "git+https://example.com/repo?branch=%EF%BF%BD#{}",
                "1".repeat(40)
            )
            .as_str()
        )
    );
}
