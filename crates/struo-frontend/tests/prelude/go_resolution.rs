use super::*;

fn resolve(body: &str) -> Result<serde_json::Value, String> {
    let source = format!(
        "{}\n{}\n{}\n{}\n{}",
        include_str!("../../prelude/common.star"),
        include_str!("../../prelude/go_state.star"),
        include_str!("../../prelude/go_resolution.star"),
        r#"
def state(path, requires = {}, go = "1.22", root = "", replacements = [], excludes = []):
    return {"module": path, "go": go, "root": root,
        "requires": [{"path": name, "version": version} for name, version in requires.items()],
        "replacements": replacements, "excludes": excludes}
def replace(path, version, new, new_version = ""):
    return {"path": path, "version": version, "replacement_path": new, "replacement_version": new_version}
"#,
        body,
    );
    let text = eval_prelude_source_to_repr(source)?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

#[test]
fn go_vendored_package_closure_keeps_transitive_module_edges_without_reprobing() {
    let source = format!(
        "{}\n{}",
        go_prelude_source(),
        r#"
def _go_native_load_errors(records):
    return []
def _go_package_lower(state, records):
    return state["modules"]
state = {
    "vendor": "vendor", "modules": ["example.com/direct"], "round": 1,
    "sources": {"example.com/direct": {"version": "v1.0.0"}, "example.com/indirect": {"version": "v1.1.0"}},
    "selected": {"example.com/direct": "v1.0.0", "example.com/indirect": "v1.1.0"},
    "module_names": {"example.com/direct": "direct", "example.com/indirect": "indirect"},
    "result": "root-ready", "name": "root", "package": "", "relative": ".", "test": False,
    "entry": {"Name": "main"}, "inventory": [], "go": "", "cgo": False,
    "toolchain": {}, "graph_files": [], "sum_files": [], "work": "",
}
records = [{"Imports": ["example.com/indirect/sub"], "Module": {"Path": "example.com/direct", "Version": "v1.0.0"}}]
result = _json_encode(_go_package_round(state, records))
"#
    );
    let text = eval_prelude_source_to_repr(source).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        serde_json::json!({"targets": ["example.com/direct", "example.com/indirect"]})
    );
}

#[test]
fn go_resolution_keeps_superseded_requirements_and_prunes_unloaded_nodes() {
    let result = resolve(
        r#"
roots = [state("app", {"a": "v1.0.0", "b": "v1.0.0"})]
summaries = {
    "a@v1.0.0": state("a", {"c": "v1.9.0"}, go = "1.16"),
    "a@v1.1.0": state("a"),
    "b@v1.0.0": state("b", {"a": "v1.1.0", "unused": "v1.0.0"}),
    "c@v1.9.0": state("c", go = "1.16"),
}
result = _json_encode(_go_resolve_versions(roots, summaries))
"#,
    )
    .unwrap();
    assert_eq!(
        result["selected"],
        serde_json::json!({"app":"", "a":"v1.1.0", "b":"v1.0.0", "c":"v1.9.0", "unused":"v1.0.0"})
    );
    assert_eq!(
        result["loaded"],
        serde_json::json!(["a@v1.0.0", "b@v1.0.0", "c@v1.9.0"])
    );
    assert_eq!(result["settled"], true);
}

#[test]
fn go_resolution_requests_missing_metadata_without_publishing_settled_choices() {
    let result = resolve(
        r#"
result = _json_encode(_go_resolve_versions([state("app", {"a":"v1.0.0", "b":"v1.2.0"})], {}))
"#,
    )
    .unwrap();
    assert_eq!(result["settled"], false);
    assert_eq!(result["requests"].as_object().unwrap().len(), 2);
    assert_eq!(result["requests"]["b@v1.2.0"]["version"], "v1.2.0");
}

#[test]
fn go_resolution_workspace_loads_upgraded_versions_and_honors_overrides() {
    let result = resolve(r#"
left = state("left", {"a":"v1.0.0"}, root = "left", replacements = [replace("a", "", "../wrong")])
right = state("right", {"a":"v1.2.0"}, root = "right", replacements = [replace("a", "", "../also-wrong")])
work = {"go":"1.22", "root":"", "replacements":[replace("a", "v1.0.0", "./old"), replace("a", "", "./current")]}
summaries = {"local:old":state("ignored", {"c":"v1.7.0"}), "local:current":state("ignored", {"c":"v1.8.0"}), "c@v1.7.0":state("c"), "c@v1.8.0":state("c")}
result = _json_encode(_go_resolve_versions([left, right], summaries, work))
"#).unwrap();
    assert_eq!(result["selected"]["a"], "v1.2.0");
    assert_eq!(result["selected"]["c"], "v1.8.0");
    assert_eq!(result["sources"]["a@v1.0.0"]["local"], "old");
    assert_eq!(result["sources"]["a@v1.2.0"]["local"], "current");
    assert_eq!(result["settled"], true);
}

#[test]
fn go_resolution_version_order_covers_numeric_prereleases_and_pseudo_versions() {
    let result = resolve(
        r#"
result = _json_encode([
    _go_version_greater("v1.10.0", "v1.9.99"),
    _go_version_greater("v2.0.0-rc.10", "v2.0.0-rc.2"),
    _go_version_greater("v2.0.0", "v2.0.0-rc.99"),
    _go_version_greater("v0.0.0-20260102000000-aaaaaaaaaaaa", "v0.0.0-20260101000000-ffffffffffff"),
    _go_version_greater("v1.2.3+incompatible", "v1.2.3"),
    _go_version_greater("v1.2.3-alpha", "v1.2.3-alpha.1"),
])
"#,
    )
    .unwrap();
    assert_eq!(
        result,
        serde_json::json!([true, true, true, true, false, false])
    );
}

#[test]
fn go_resolution_same_remote_replacement_agrees_across_member_directories() {
    let result = resolve(r#"
left = state("left", {"a":"v1.0.0"}, root = "left", replacements = [replace("a", "", "mirror", "v1.5.0")])
right = state("right", {"a":"v1.0.0"}, root = "right", replacements = [replace("a", "", "mirror", "v1.5.0")])
result = _json_encode(_go_resolve_versions([left, right], {"mirror@v1.5.0":state("mirror")}, {"go":"1.22", "replacements":[]}))
"#).unwrap();
    assert_eq!(result["settled"], true);
    assert_eq!(result["selected"]["a"], "v1.0.0");
}

#[test]
fn go_resolution_exclusions_apply_to_dependency_edges_not_dependency_local_policy() {
    let result = resolve(r#"
roots = [state("app", {"a":"v1.0.0", "b":"v1.0.0"}, excludes = [{"path":"c", "version":"v1.9.0"}])]
summaries = {"a@v1.0.0":state("a", {"c":"v1.9.0"}), "b@v1.0.0":state("b", {"c":"v1.4.0"}, excludes = [{"path":"c", "version":"v1.4.0"}])}
result = _json_encode(_go_resolve_versions(roots, summaries))
"#).unwrap();
    assert_eq!(result["selected"]["c"], "v1.4.0");
    assert_eq!(result["settled"], true);
}

#[test]
fn go_resolution_normalizes_local_policy_and_checks_unused_conflicts() {
    let result = resolve(r#"
left = state("left", {"a":"v1.0.0"}, root = "left", replacements = [replace("a", "", "../shared")])
right = state("right", {"a":"v1.0.0"}, root = "right", replacements = [replace("a", "", "../shared")])
result = _json_encode(_go_resolve_versions([left, right], {}, {"go":"1.22", "replacements":[]}))
"#).unwrap();
    assert!(result["requests"].get("local:shared").is_some());
    let error = resolve(
        r#"
left = state("left", replacements = [replace("a", "", "mirror", "v1.0.0")])
right = state("right", replacements = [replace("a", "", "mirror", "v1.1.0")])
result = _json_encode(_go_resolve_versions([left, right], {}, {"replacements":[]}))
"#,
    )
    .unwrap_err();
    assert!(
        error.contains("Conflicting Go workspace replacements"),
        "{error}"
    );
}

#[test]
fn go_resolution_keeps_main_module_sources_and_rejects_workspace_main_override() {
    let result = resolve(
        r#"
app = state("app", root = "app", replacements = [replace("app", "", "../wrong")])
result = _json_encode(_go_resolve_versions([app], {}, {"go":"1.22", "replacements":[]}))
"#,
    )
    .unwrap();
    assert_eq!(result["sources"]["app@"]["local"], "app");
    let error = resolve(r#"
result = _json_encode(_go_resolve_versions([state("app")], {}, {"replacements":[replace("app", "", "./wrong")]}))
"#).unwrap_err();
    assert!(error.contains("workspace main module"), "{error}");
}

#[test]
fn go_resolution_budgets_unique_loads_at_exact_boundary() {
    let result = resolve(
        r#"
requirements = {"dep" + str(i):"v1.0.0" for i in range(100)}
summaries = {path + "@v1.0.0":state(path, requirements, go = "1.16") for path in requirements}
graph = _go_resolve_versions([state("app", requirements, go = "1.16")], summaries, limit = 100)
result = _json_encode([graph["settled"], len(graph["loaded"])])
"#,
    )
    .unwrap();
    assert_eq!(result, serde_json::json!([true, 100]));
    let error = resolve(r#"
result = _json_encode(_go_resolve_versions([state("app", {"a":"v1.0.0", "b":"v1.0.0"})], {}, limit = 1))
"#).unwrap_err();
    assert!(error.contains("work limit"), "{error}");
}

#[test]
fn go_resolution_validates_strict_language_requirements_before_settling() {
    let error = resolve(r#"
result = _json_encode(_go_resolve_versions([state("app", {"a":"v1.0.0"}, go = "1.22")], {"a@v1.0.0":state("a", go = "1.99.0")}))
"#).unwrap_err();
    assert!(error.contains("Go language version"), "{error}");
}

#[test]
fn go_resolution_orders_language_prereleases_before_patch_zero() {
    let result = resolve(r#"
result = _json_encode(_go_resolve_versions([state("app", {"a":"v1.0.0"}, go = "1.27.0")], {"a@v1.0.0":state("a", go = "1.27rc1")}))
"#).unwrap();
    assert_eq!(result["settled"], true);
    let result = resolve(r#"
result = _json_encode([_go_language_key("1.27") < _go_language_key("1.27beta1"), _go_language_key("1.27beta2") < _go_language_key("1.27rc1"), _go_language_key("1.27rc1") < _go_language_key("1.27.0")])
"#).unwrap();
    assert_eq!(result, serde_json::json!([true, true, true]));
}

#[test]
fn go_resolution_main_modules_override_versioned_cycle_requirements() {
    let result = resolve(r#"
result = _json_encode(_go_resolve_versions([state("app", {"a":"v1.0.0"}, go = "1.16")], {"a@v1.0.0":state("a", {"app":"v1.9.0"}, go = "1.16")}))
"#).unwrap();
    assert_eq!(result["settled"], true);
    assert_eq!(result["selected"]["app"], "");
}
