use super::{all_prelude_source, eval_prelude_string_function_in, starlark_string_literal};

fn update(source: &str, edits: &str) -> Result<String, String> {
    eval_prelude_string_function_in(
        all_prelude_source(),
        "zig_update_manifest",
        &format!("({}, {edits})", starlark_string_literal(source)),
    )
}

#[test]
fn zig_manifest_updates_preserve_unedited_bytes_and_lazy_state() {
    let source = concat!(
        "// header\r\n.{\r\n",
        "    .name = .app, .version = \"1.0.0\",\r\n",
        "    .dependencies = .{\r\n",
        "        .@\"ma\\x74h\" = .{ .url = \"old\", // mirror\r\n",
        "            .hash = \"old-hash\", .lazy = true },\r\n",
        "        .other = .{ .path = \"other\" }, // keep\r\n",
        "    },\r\n",
        "    .paths = .{ \"build.zig\", \"src\" },\r\n",
        "}\r\n",
    );
    assert_eq!(update(source, "{}").unwrap(), source);
    assert_eq!(
        update(source, r#"{"math": {"url": "new", "hash": "new-hash"}}"#).unwrap(),
        source
            .replace("\"old\"", "\"new\"")
            .replace("\"old-hash\"", "\"new-hash\"")
    );
}

#[test]
fn zig_manifest_converts_locations_without_losing_other_fields() {
    let source = ".{ .dependencies = .{ .a = .{ .path = \"local\", .lazy = true } } }";
    let remote = update(
        source,
        r#"{"a": {"url": "https://host/a.tar.gz", "hash": "pin"}}"#,
    )
    .unwrap();
    assert!(!remote.contains(".path"), "{remote}");
    assert!(
        remote.contains(".url = \"https://host/a.tar.gz\""),
        "{remote}"
    );
    assert!(remote.contains(".hash = \"pin\""), "{remote}");
    assert!(remote.contains(".lazy = true"), "{remote}");
    let local = update(&remote, r#"{"a": {"path": "../shared", "lazy": None}}"#).unwrap();
    assert!(
        !local.contains(".url") && !local.contains(".hash"),
        "{local}"
    );
    assert!(!local.contains(".lazy"), "{local}");
    assert!(local.contains(".path = \"../shared\""), "{local}");
}

#[test]
fn zig_manifest_adds_and_removes_entries_with_or_without_trailing_commas() {
    for source in [
        ".{ .name = .app }",
        ".{ .name = .app, }",
        ".{ .dependencies = .{} }",
    ] {
        let first = update(source, r#"{"z": {"path": "z"}, "a-b": {"path": "a"}}"#).unwrap();
        let reversed = update(source, r#"{"a-b": {"path": "a"}, "z": {"path": "z"}}"#).unwrap();
        assert_eq!(first, reversed);
        assert!(first.contains(".@\"a-b\" = .{ .path = \"a\" }"), "{first}");
        assert!(
            first.find("a-b").unwrap() < first.find(".@\"z\" =").unwrap(),
            "{first}"
        );
        let removed = update(&first, r#"{"a-b": None, "z": None}"#).unwrap();
        assert!(!removed.contains(".path"), "{removed}");
    }
    let source = ".{ .dependencies = .{ .a = .{ .path = \"a\" }, .b = .{ .path = \"b\" } } }";
    let result = update(source, r#"{"a": None}"#).unwrap();
    assert_eq!(result, source.replace(".a = .{ .path = \"a\" },", ""));
}

#[test]
fn zig_manifest_matches_unicode_aliases_and_does_not_select_nested_dependencies() {
    let source = r#".{ .ignored = .{ .dependencies = .{} }, .dependencies = .{ .@"caf\u{e9}" = .{ .path = "old" } } }"#;
    assert_eq!(
        update(source, r#"{"café": {"path": "new"}}"#).unwrap(),
        source.replace("\"old\"", "\"new\"")
    );
    let source = r#".{ .dependencies = .{ .@"caf\xc3\xa9" = .{ .path = "old" } } }"#;
    assert_eq!(
        update(source, r#"{"café": {"path": "new"}}"#).unwrap(),
        source.replace("\"old\"", "\"new\"")
    );
}

#[test]
fn zig_manifest_rejects_ambiguous_or_unpinned_updates() {
    let source = r#".{ .dependencies = .{ .a = .{ .url = "old" } } }"#;
    for edits in [
        r#"{"a": {"url": "new"}}"#,
        r#"{"a": {"url": "new", "path": "local", "hash": "pin"}}"#,
        r#"{"a": {"hash": "pin", "lazy": "true"}}"#,
        r#"{"a": {"hash": "pin", "typo": "value"}}"#,
    ] {
        assert!(update(source, edits).is_err(), "accepted {edits}");
    }
    assert!(update(
        ".{ .dependencies = .{ .a = .{}, .a = .{} } }",
        r#"{"a": None}"#
    )
    .is_err());
}

#[test]
fn zig_manifest_preserves_opaque_native_values_and_padded_unicode_aliases() {
    for value in ["','", "'{'", "'\"'", r#""\xff""#, "'\\\''"] {
        let source = format!(
            r#".{{ .unknown = {value}, .dependencies = .{{ .a = .{{ .path = "old", .unknown = {value} }} }} }}"#
        );
        assert_eq!(
            update(&source, r#"{"a": {"path": "new"}}"#).unwrap(),
            source.replace("\"old\"", "\"new\"")
        );
    }
    let source = r#".{ .dependencies = .{ .@"\u{0000061}" = .{ .path = "old" } } }"#;
    assert_eq!(
        update(source, r#"{"a": {"path": "new"}}"#).unwrap(),
        source.replace("\"old\"", "\"new\"")
    );
    let source =
        r#".{ .dependencies = .{ .@"\xff" = .{ .path = "opaque" }, .a = .{ .path = "old" } } }"#;
    assert_eq!(
        update(source, r#"{"a": {"path": "new"}}"#).unwrap(),
        source.replace("\"old\"", "\"new\"")
    );
}

#[test]
fn zig_manifest_graph_reader_ignores_unknown_native_values() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("local/src")).unwrap();
    std::fs::write(
        temp.path().join("local/src/root.zig"),
        "pub const value = 7;",
    )
    .unwrap();
    std::fs::write(
        temp.path().join("local/build.zig.zon"),
        ".{ .name = .local, .unknown = \"\\xff\" }",
    )
    .unwrap();
    std::fs::write(temp.path().join("build.zig.zon"), r#".{ .@"\xff" = 1, .unknown = "\xff", .character = ',', .dependencies = .{ .local = .{ .path = "local" } } }"#).unwrap();
    std::fs::write(temp.path().join("struo.toml"), "[[target]]\nname = \"deps\"\nkind = \"zig_dependencies\"\nsrcs = [\"build.zig.zon\", \"local/build.zig.zon\"]\n").unwrap();
    let graph = struo_frontend::load_graph_workspace(temp.path()).unwrap();
    assert!(graph.iter().any(|target| target.kind == "zig_package"));
}

#[cfg(unix)]
#[test]
#[ignore = "requires SPEC_ZIG pointing to native Zig 0.16 and tar"]
fn zig_manifest_proposals_are_accepted_by_native_zig() {
    use std::process::{Command, Output};

    fn success(output: Output) -> String {
        assert!(
            output.status.success(),
            "stdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    let zig = std::env::var("SPEC_ZIG").expect("set SPEC_ZIG");
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let probe = temp.path().join("probe");
    let package = temp.path().join("package");
    for dir in [&home, &probe, &package, &probe.join("local")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(package.join("payload.txt"), "verified bytes\n").unwrap();
    std::fs::write(
        probe.join("build.zig"),
        "pub fn build(_: *@import(\"std\").Build) void {}\n",
    )
    .unwrap();
    std::fs::write(probe.join("local/build.zig.zon"), ".{ .name = .leaf, .version = \"1.0.0\", .fingerprint = 0xc69f00e75e70192d, .paths = .{\"\"} }").unwrap();
    let archive = temp.path().join("package.tar.gz");
    success(
        Command::new("tar")
            .args(["czf"])
            .arg(&archive)
            .arg("-C")
            .arg(&package)
            .arg("payload.txt")
            .output()
            .unwrap(),
    );
    let pin = success(
        Command::new(&zig)
            .current_dir(&probe)
            .env("HOME", &home)
            .arg("fetch")
            .arg(&archive)
            .output()
            .unwrap(),
    );
    let pin = pin.trim();
    let url = format!("file://{}", archive.display());
    let original = concat!(
        "// kept\r\n.{ .name = .app, .version = \"0.0.0\", .fingerprint = 0xc96e70cfce20ab8f, .paths = .{\"\"},\r\n",
        " .note =\r\n\\\\keep }, .fake = .{ // literal\r\n,\r\n",
        " .character = ',', .raw = \"\\xff\",\r\n",
        " .dependencies = .{ .@\"ex\\u{0000069}sting\" = .{ .path = \"local\", .lazy = true }, .deletion = .{ .path = \"local\" } } }\r\n",
    );
    let source_path = temp.path().join("original.zon");
    std::fs::write(&source_path, original).unwrap();
    let pinned = update(original, &format!(r#"{{"existing": {{"url": {}, "hash": {}, "lazy": False}}, "deletion": None, "test": {{"path": "local"}}}}"#, starlark_string_literal(&url), starlark_string_literal(pin))).unwrap();
    let local = update(
        &pinned,
        r#"{"existing": {"path": "local", "lazy": None}, "café": {"path": "local"}}"#,
    )
    .unwrap();
    let unpinned = original.replace(
        ".path = \"local\", .lazy = true",
        &format!(".url = {}", starlark_string_literal(&url)),
    );
    let inserted_hash = update(
        &unpinned,
        &format!(
            r#"{{"existing": {{"hash": {}}}}}"#,
            starlark_string_literal(pin)
        ),
    )
    .unwrap();
    for proposal in [&pinned, &local, &inserted_hash] {
        std::fs::write(probe.join("build.zig.zon"), proposal).unwrap();
        success(
            Command::new(&zig)
                .current_dir(&probe)
                .env("HOME", &home)
                .args(["build", "--fetch"])
                .output()
                .unwrap(),
        );
        assert_eq!(std::fs::read_to_string(&source_path).unwrap(), original);
    }
    assert_eq!(
        std::fs::read_to_string(probe.join("zig-pkg").join(pin).join("payload.txt")).unwrap(),
        "verified bytes\n"
    );
}
