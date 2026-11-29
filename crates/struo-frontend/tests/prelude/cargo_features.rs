use super::*;
use serde_json::json;

fn activate(package: &serde_json::Value, features: &[&str], defaults: bool) -> serde_json::Value {
    serde_json::from_str(
        &eval_prelude_source_to_repr(format!(
            "{}\nresult = _json_encode(_cargo_feature_closure(json_decode({:?}), json_decode({:?}), default_features = {}))\n",
            all_prelude_source(),
            package.to_string(),
            json!(features).to_string(),
            if defaults { "True" } else { "False" },
        ))
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn cargo_features_keep_weak_requests_until_a_namespaced_optional_dependency_activates() {
    let package = json!({
        "name": "app", "features": {"weak": ["codec?/simd"], "use-codec": ["dep:codec"], "strong": ["codec/simd"]},
        "dependencies": [{"name": "implementation", "alias": "codec", "optional": true, "features": ["base"], "default_features": false}]
    });
    let weak = activate(&package, &["weak"], false);
    assert_eq!(weak["status"], "resolved");
    assert_eq!(weak["features"], json!(["weak"]));
    assert_eq!(weak["dependencies"], json!([]));
    let both = activate(&package, &["weak", "use-codec"], false);
    assert_eq!(both["features"], json!(["use-codec", "weak"]));
    assert_eq!(both["dependencies"][0]["features"], json!(["base", "simd"]));
    assert_eq!(both["dependencies"][0]["default_features"], false);
    let strong = activate(&package, &["strong"], false);
    assert_eq!(strong["features"], json!(["strong"]));
    assert_eq!(
        strong["dependencies"][0]["features"],
        json!(["base", "simd"])
    );
    assert_eq!(activate(&package, &["codec"], false)["status"], "conflict");
    assert_eq!(
        both,
        activate(&package, &["use-codec", "weak", "weak"], false)
    );
}

#[test]
fn cargo_features_follow_default_aliases_and_cycles_without_mutating_metadata() {
    let package = json!({
        "name": "app", "features": {"default": ["bundle"], "bundle": ["renamed/fast"], "renamed": ["extra"], "extra": ["bundle"]},
        "dependencies": [{"name": "implementation", "alias": "renamed", "optional": true}]
    });
    let before = package.clone();
    let result = activate(&package, &[], true);
    assert_eq!(result["status"], "resolved");
    assert_eq!(
        result["features"],
        json!(["bundle", "default", "extra", "renamed"])
    );
    assert_eq!(result["dependencies"][0]["features"], json!(["fast"]));
    assert_eq!(activate(&package, &[], false)["dependencies"], json!([]));
    assert_eq!(package, before);
}

#[test]
fn cargo_features_bound_metadata_and_dependency_feature_strings() {
    let result = eval_prelude_source_to_repr(format!(
        "{}\npackages = [{{\"features\": {{\"f\" + str(i): [] for i in range(2000)}}}}, {{\"features\": {{\"f\" * 2000: []}}}}, {{\"dependencies\": [{{\"name\": \"leaf\", \"features\": [\"f\" * 2000]}}]}}]\nresult = repr([_cargo_feature_closure(p, [], budget = [1000])[\"status\"] for p in packages])\n", all_prelude_source()
    )).unwrap();
    assert_eq!(result, r#"["limit", "limit", "limit"]"#);
}
