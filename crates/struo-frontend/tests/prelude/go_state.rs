use serde_json::{json, Value};

use super::{eval_prelude_source_to_repr, starlark_string_literal};

pub(super) fn run(expression: &str) -> Result<Value, String> {
    let source = format!(
        "{}\n{}\nresult = _json_encode({expression})\n",
        include_str!("../../prelude/common.star"),
        include_str!("../../prelude/go_state.star")
    );
    let output = eval_prelude_source_to_repr(source)?;
    serde_json::from_str(&output).map_err(|error| error.to_string())
}

fn parse(text: &str, path: &str) -> Result<Value, String> {
    run(&format!(
        "_go_state_parse({}, {})",
        starlark_string_literal(text),
        starlark_string_literal(path)
    ))
}

fn update(text: &str, versions: &Value) -> Result<Value, String> {
    run(&format!(
        "_go_state_require_versions(_go_state_parse({}, 'go.mod'), json_decode({}))",
        starlark_string_literal(text),
        starlark_string_literal(&versions.to_string())
    ))
}

fn sums(text: &str, records: &[String]) -> Result<Value, String> {
    run(&format!(
        "_go_state_update_sums({}, {})",
        starlark_string_literal(text),
        serde_json::to_string(records).unwrap()
    ))
}

fn sum(path: &str, version: &str, letter: char) -> String {
    format!("{path} {version} h1:{}A=", letter.to_string().repeat(42))
}

#[test]
fn go_state_tidy_sets_complete_requirements_and_directness() {
    let text = "// heading\nmodule example.com/app\ngo 1.22\nrequire (\n example.com/unused v1.0.0\n example.com/a v1.0.0 // indirect; retain explanation\n example.com/b v1.1.0 // explanation\n)\nreplace example.com/a => ./local\n";
    let expression = format!(
        "_go_state_set_requirements(_go_state_parse({}, 'go.mod'), {{'example.com/a': 'v1.2.0', 'example.com/b': 'v1.1.0', 'example.com/new': 'v1.0.0'}}, {{'example.com/a': True}})",
        starlark_string_literal(text)
    );
    let changed = run(&expression).unwrap();
    let changed = changed.as_str().unwrap();
    assert!(changed.starts_with("// heading\nmodule example.com/app\ngo 1.22\n"));
    assert!(changed.ends_with("require example.com/new v1.0.0 // indirect\n"));
    assert!(changed.contains("replace example.com/a => ./local\n"));
    assert!(changed.contains("example.com/a v1.2.0 // retain explanation\n"));
    assert!(changed.contains("example.com/b v1.1.0 // indirect; explanation\n"));
    assert_eq!(
        parse(changed, "go.mod").unwrap()["requires"],
        json!([
            {"path": "example.com/a", "version": "v1.2.0", "indirect": false},
            {"path": "example.com/b", "version": "v1.1.0", "indirect": true},
            {"path": "example.com/new", "version": "v1.0.0", "indirect": true}
        ])
    );
}

#[test]
fn go_state_parses_module_blocks_quotes_and_opaque_directives() {
    let text = "// heading\nmodule \"example.com/main\"\ngo 1.23.0\ntoolchain go1.23.4\nrequire (\n\t\"example.com/a\" \"v1.2.3\" // indirect; keep this\n\texample.com/b v2.0.0+incompatible // direct\n)\nexclude example.com/a v1.1.0\nexclude (\n example.com/b v1.0.0\n)\nreplace (\n example.com/a => \"../a space//dir\"\n example.com/b v2.0.0+incompatible => example.net/b v2.1.0+incompatible\n)\nretract [v0.1.0, v0.2.0] // future syntax stays\nfuture (\n arbitrary tokens => [ x ]\n)\n";
    let state = parse(text, "nested/go.mod").unwrap();
    assert_eq!(state["module"], "example.com/main");
    assert_eq!(state["go"], "1.23.0");
    assert_eq!(state["toolchain"], "go1.23.4");
    assert_eq!(state["text"], text);
    assert_eq!(
        state["requires"],
        json!([
            {"path": "example.com/a", "version": "v1.2.3", "indirect": true},
            {"path": "example.com/b", "version": "v2.0.0+incompatible", "indirect": false}
        ])
    );
    assert_eq!(
        state["excludes"],
        json!([
            {"path": "example.com/a", "version": "v1.1.0"},
            {"path": "example.com/b", "version": "v1.0.0"}
        ])
    );
    assert_eq!(
        state["replacements"],
        json!([
            {"path": "example.com/a", "version": "", "replacement_path": "../a space//dir", "replacement_version": ""},
            {"path": "example.com/b", "version": "v2.0.0+incompatible", "replacement_path": "example.net/b", "replacement_version": "v2.1.0+incompatible"}
        ])
    );
    assert_eq!(update(text, &json!({})).unwrap(), text);
    assert_eq!(
        update(text, &json!({"example.com/a": "v1.4.0"})).unwrap(),
        text.replace("\"v1.2.3\"", "\"v1.4.0\"")
    );
}

#[test]
fn go_state_workspace_replacements_are_asymmetric() {
    let text = "go 1.23\nuse \"./a space\"\nuse (\n ./b // member\n \"./c\\\\d\"\n)\nreplace example.com/a v1.0.0 => ../local\nreplace example.com/b => example.net/b v1.2.3\n";
    let state = parse(text, "go.work").unwrap();
    assert_eq!(state["module"], "");
    assert_eq!(state["uses"], json!(["./a space", "./b", "./c\\d"]));
    assert_eq!(state["replacements"][0]["version"], "v1.0.0");
    assert_eq!(state["replacements"][0]["replacement_version"], "");
    assert_eq!(state["replacements"][1]["version"], "");
    assert_eq!(state["replacements"][1]["replacement_version"], "v1.2.3");
    assert_eq!(
        parse("module example.com/m\n", "go.mod").unwrap()["go"],
        "1.16"
    );
}

#[test]
fn go_state_updates_only_requested_version_spans_and_appends_missing_requires() {
    let text = "module example.com/m\r\nrequire (\r\n\t\"example.com/a\"  \"v1.0.0\"\t// indirect\r\n example.com/untouched v1.0.0\r\n)\r\n// tail";
    assert_eq!(
        update(text, &json!({"example.com/a": "v1.0.0"})).unwrap(),
        text
    );
    assert_eq!(update(text, &json!({})).unwrap(), text);
    let changed = update(
        text,
        &json!({"example.com/a": "v1.2.0", "example.com/new": "v0.1.0"}),
    )
    .unwrap();
    let expected =
        text.replace("\"v1.0.0\"", "\"v1.2.0\"") + "\r\nrequire example.com/new v0.1.0\r\n";
    assert_eq!(changed, expected);
    let selected = json!({"example.com/a": "v1.2.0", "example.com/new": "v0.1.0"});
    assert_eq!(update(&expected, &selected).unwrap(), expected);
    assert!(update(text, &json!({"example.com/a": ""})).is_err());
    assert!(update(text, &json!({"example.com/a": null})).is_err());
}

#[test]
fn go_state_rejects_malformed_supported_directives_with_source_context() {
    for text in [
        "module\n",
        "module a b\n",
        "module a\nmodule b\n",
        "go banana\n",
        "go 1.23\ngo 1.24\n",
        "toolchain\n",
        "require a\n",
        "require a v1.0.0 extra\n",
        "require a nope\n",
        "require (\n a v1.0.0\n",
        "require (\n a v1.0.0\n) extra\n",
        "require \"unterminated v1.0.0\n",
        "exclude (\n a\n)\n",
        "use a b\n",
        "replace a =>\n",
        "replace a b c => d\n",
        "replace a => example.com/b\n",
        "replace a => ./local v1.0.0\n",
        "require 'a' v1.0.0\n",
    ] {
        let error = parse(text, "fixture/go.mod").unwrap_err();
        assert!(error.contains("fixture/go.mod:"), "{text:?}: {error}");
    }
}

#[test]
fn go_state_sums_are_additive_authenticated_and_semantically_noop() {
    let a = sum("example.com/a", "v1.0.0", 'A');
    let text = format!(
        "  {}\r\n\r\nexample.com/a v1.0.0 future:opaque\r\n",
        a.replace(' ', "\t")
    );
    assert_eq!(sums(&text, &[]).unwrap(), text);
    assert_eq!(sums(&text, std::slice::from_ref(&a)).unwrap(), text);
    let b = sum("example.com/b", "v1.0.0/go.mod", 'A');
    let merged = sums(&text, &[b.clone(), b.clone()]).unwrap();
    assert_eq!(
        merged,
        format!("example.com/a v1.0.0 future:opaque\n{a}\n{b}\n")
    );
    assert_eq!(
        sums("", std::slice::from_ref(&a)).unwrap(),
        format!("{a}\n")
    );
    assert!(sums(&format!("{a}\n"), &[sum("example.com/a", "v1.0.0", 'B')]).is_err());
    assert!(sums(
        &format!("{a}\n{}\n", sum("example.com/a", "v1.0.0", 'B')),
        &[]
    )
    .is_err());
    let conflict = sums("", &[a.clone(), sum("example.com/a", "v1.0.0", 'B')]).unwrap_err();
    assert!(conflict.contains("conflicting h1"), "{conflict}");
    for corrupt in [
        "only two",
        "a v1.0.0 h1:short",
        "a v1.0.0 h1:!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!=",
        "a v1.0.0 h1:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
    ] {
        assert!(sums(corrupt, &[]).is_err(), "{corrupt}");
        assert!(sums("", &[corrupt.into()]).is_err(), "{corrupt}");
    }
    assert!(sums("", &[String::new()]).is_err());
    assert!(sums("", &[format!("{a}\n{b}")]).is_err());
}

#[test]
fn go_state_sum_order_is_native_semver_not_lexical() {
    let versions = [
        "v1.10.0",
        "v1.2.0",
        "v1.2.0/go.mod",
        "v1.2.0-rc.10",
        "v1.2.0-rc.2",
        "v1.2.0-beta",
        "v1.2.0-1",
    ];
    let records = versions.map(|version| sum("example.com/a", version, 'A'));
    let expected = [
        "v1.2.0-1",
        "v1.2.0-beta",
        "v1.2.0-rc.2",
        "v1.2.0-rc.10",
        "v1.2.0",
        "v1.2.0/go.mod",
        "v1.10.0",
    ]
    .map(|version| sum("example.com/a", version, 'A') + "\n")
    .concat();
    assert_eq!(sums("", &records).unwrap(), expected);
}

#[test]
fn go_state_decodes_go_quoted_escapes_without_rewriting_them() {
    let text = "module \"example.com/\\u006d\\x61\\151n\"\nuse \"./caf\\xc3\\xa9/\\U0001f600\"\nrequire example.com/a v1.0.0 // indirect note is not a marker\n";
    let state = parse(text, "go.mod").unwrap();
    assert_eq!(state["module"], "example.com/main");
    assert_eq!(state["uses"], json!(["./café/😀"]));
    assert_eq!(state["requires"][0]["indirect"], false);
    assert_eq!(update(text, &json!({})).unwrap(), text);
    for text in ["module \"a\"suffix\n", "use \"\\q\"\n", "use \"\\uD800\"\n"] {
        assert!(parse(text, "go.mod").is_err());
    }
}

#[test]
fn go_state_matches_native_readers_and_native_accepts_edited_module() {
    use std::process::Command;

    use tempfile::TempDir;

    let directory = TempDir::new().unwrap();
    let module = "module example.com/main\ngo 1.23\nrequire (\n example.com/a v1.0.0 // indirect\n)\nexclude example.com/a v1.0.1\nreplace example.com/a => \"../a space\"\n";
    let workspace = "go 1.23\nuse (\n \"./a space\"\n ./b\n)\nreplace example.com/a v1.0.0 => example.net/a v1.1.0\n";
    std::fs::write(directory.path().join("go.mod"), module).unwrap();
    std::fs::write(directory.path().join("go.work"), workspace).unwrap();
    let native = |kind: &str| {
        let output = Command::new("go")
            .args([kind, "edit", "-json"])
            .arg(if kind == "mod" { "go.mod" } else { "go.work" })
            .env("GOTOOLCHAIN", "local")
            .env("GOWORK", "off")
            .current_dir(directory.path())
            .output()
            .expect("native Go is required for the state encoding oracle");
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let state = parse(module, "go.mod").unwrap();
    let oracle = native("mod");
    assert_eq!(state["module"], oracle["Module"]["Path"]);
    assert_eq!(state["go"], oracle["Go"]);
    assert_eq!(state["requires"][0]["path"], oracle["Require"][0]["Path"]);
    assert_eq!(
        state["requires"][0]["version"],
        oracle["Require"][0]["Version"]
    );
    assert_eq!(
        state["requires"][0]["indirect"],
        oracle["Require"][0]["Indirect"]
    );
    assert_eq!(
        state["replacements"][0]["replacement_path"],
        oracle["Replace"][0]["New"]["Path"]
    );
    let edited = update(
        module,
        &json!({"example.com/a": "v1.2.3", "example.com/b": "v1.0.0"}),
    )
    .unwrap();
    std::fs::write(directory.path().join("go.mod"), edited.as_str().unwrap()).unwrap();
    let oracle = native("mod");
    assert_eq!(oracle["Require"][0]["Version"], "v1.2.3");
    assert_eq!(oracle["Require"][1]["Path"], "example.com/b");
    let state = parse(workspace, "go.work").unwrap();
    let oracle = native("work");
    assert_eq!(state["uses"][0], oracle["Use"][0]["DiskPath"]);
    assert_eq!(state["uses"][1], oracle["Use"][1]["DiskPath"]);
    assert_eq!(
        state["replacements"][0]["version"],
        oracle["Replace"][0]["Old"]["Version"]
    );
    assert_eq!(
        state["replacements"][0]["replacement_version"],
        oracle["Replace"][0]["New"]["Version"]
    );
}

#[test]
fn go_state_canonicalizes_interpreted_versions_without_rewriting_native_text() {
    let text =
        "module example.com/app\nrequire example.com/b v1.2\nrequire example.com/c v1.0.0+build\n";
    let state = parse(text, "go.mod").unwrap();
    assert_eq!(state["requires"][0]["version"], "v1.2.0");
    assert_eq!(state["requires"][1]["version"], "v1.0.0");
    assert_eq!(
        update(
            text,
            &json!({"example.com/b":"v1.2.0", "example.com/c":"v1.0.0"})
        )
        .unwrap(),
        text
    );
}

#[test]
fn go_state_distinguishes_dependency_policy_from_main_and_workspace_syntax() {
    let text =
        "module example.com/a\ngo 1.22\nreplace broken\nexclude broken\ntoolchain nonsense\n";
    let state = run(&format!(
        "_go_state_parse({}, 'module.mod', mode = 'dependency')",
        starlark_string_literal(text)
    ))
    .unwrap();
    assert!(state["replacements"].as_array().unwrap().is_empty());
    let lax = run("_go_state_parse('module example.com/a\\ngo v1.22.0\\ntoolchain (\\n nonsense\\n)\\n', 'module.mod', mode = 'dependency')").unwrap();
    assert_eq!(lax["go"], "1.22");
    for (text, mode) in [
        ("go \"1.22\"\n", "module"),
        ("use ./member\n", "module"),
        ("module example.com/a\n", "workspace"),
        ("future statement\n", "module"),
    ] {
        assert!(
            run(&format!(
                "_go_state_parse({}, 'native', mode = '{}')",
                starlark_string_literal(text),
                mode
            ))
            .is_err(),
            "{text}"
        );
    }
}

#[test]
fn go_state_require_updates_reject_path_major_mismatch_and_keep_native_exceptions() {
    let text = "module example.com/app\nrequire example.com/a/v2 v2.0.0\n";
    assert!(update(text, &json!({"example.com/a/v2":"v1.0.0"})).is_err());
    assert!(parse("require example.com/a v2.0.0\n", "go.mod").is_err());
    assert!(parse("require example.com/a/v1 v1.0.0\n", "go.mod").is_err());
    assert!(parse("replace example.com/a/v1 => ./local\n", "go.mod").is_err());
    assert!(parse("require example.com/a v1+build\n", "go.mod").is_err());
    assert!(parse("require example.com/a v2.0.0+incompatible\nrequire gopkg.in/check.v1 v0.0.0-20161208181325-20d25e280405\n", "go.mod").is_ok());
}
