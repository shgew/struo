use std::collections::BTreeMap;

use serde_json::{json, Value as Json};
use starlark::environment::Module;
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect};
use struo_frontend::analysis::globals_for_prelude;

#[allow(clippy::needless_pass_by_value)]
fn run(source: &str, modules: BTreeMap<&str, &str>, capture: bool) -> Result<Json, String> {
    let outer = format!(
        "result = evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {}, recording = True, capture_errors = {})",
        serde_json::to_string(source).unwrap(),
        serde_json::to_string(&modules).unwrap(),
        if capture { "True" } else { "False" },
    );
    Module::with_temp_heap(|module| {
        let ast = AstModule::parse("test.star", outer, &Dialect::Standard)
            .map_err(|error| error.to_string())?;
        Evaluator::new(&module)
            .eval_module(ast, &globals_for_prelude())
            .map_err(|error| error.to_string())?;
        module
            .get("result")
            .unwrap()
            .to_json_value()
            .map_err(|error| error.to_string())
    })
}

const PREAMBLE: &str = r#"
def handler(member, args, kwargs):
    return member
def exported(name):
    record_intent({"export": name})
"#;

#[test]
fn proxy_exports_notify_each_top_level_binding_not_local_or_nested_values() {
    let source = format!(
        r"{PREAMBLE}
def make():
    local = invocation_proxy({{}}, handler, on_export = exported)
    return local
first = make()
second = first
second = first
_private = first
items = [first]
plain = invocation_proxy({{}}, handler)
value = [first.member(), plain.member()]
"
    );
    let result = run(&source, BTreeMap::new(), false).unwrap();
    assert_eq!(result["exports"], json!({"value": ["member", "member"]}));
    assert_eq!(
        result["records"],
        json!([
            {"export": "first"}, {"export": "second"},
            {"export": "second"}, {"export": "_private"},
        ])
    );
}

#[test]
fn proxy_exports_freeze_and_rebinding_preserve_prelude_identity() {
    let module = format!(
        r#"{PREAMBLE}
def make(origin):
    def origin_export(name):
        record_intent({{"origin": origin, "export": name}})
        return invocation_proxy({{}}, handler)
    return invocation_proxy({{}}, handler, on_export = origin_export)
original = make("opaque/module")
"#
    );
    let source =
        "load('opaque/module', imported = 'original')\nrebound = imported\nvalue = rebound.call()";
    for _ in 0..2 {
        let result = run(
            source,
            BTreeMap::from([("opaque/module", module.as_str())]),
            false,
        )
        .unwrap();
        assert_eq!(
            result["records"],
            json!([
                {"origin": "opaque/module", "export": "original"},
                {"origin": "opaque/module", "export": "rebound"},
            ])
        );
        assert_eq!(result["exports"], json!({"value": "call"}));
    }
}

#[test]
fn proxy_exports_callback_failure_precedes_binding_and_can_be_captured() {
    let source = format!(
        r#"{PREAMBLE}
def stop(name):
    record_intent({{"export": name}})
    fail("export stopped")
value = 7
value = invocation_proxy({{}}, handler, on_export = stop)
record_intent({{"unexpected": True}})
"#
    );
    let result = run(&source, BTreeMap::new(), true).unwrap();
    assert_eq!(result["exports"], json!({"value": 7}));
    assert_eq!(result["records"], json!([{"export": "value"}]));
    assert!(result["error"].as_str().unwrap().contains("export stopped"));
}

#[test]
fn proxy_exports_require_source_callbacks_and_bound_names_and_total_work() {
    for callback in ["len", "struct", "31", "[]"] {
        let source =
            format!("{PREAMBLE}\nvalue = invocation_proxy({{}}, handler, on_export = {callback})");
        let error = run(&source, BTreeMap::new(), false).unwrap_err();
        assert!(error.contains("source-defined"), "{error}");
    }
    let source = format!("{PREAMBLE}\nplain = invocation_proxy({{}}, handler, on_export = None)\nvalue = plain.member()");
    assert!(run(&source, BTreeMap::new(), false).unwrap()["records"]
        .as_array()
        .unwrap()
        .is_empty());
    let source = format!(
        "{PREAMBLE}\n{} = invocation_proxy({{}}, handler, on_export = exported)\nvalue = 7",
        "x".repeat(1024)
    );
    assert_eq!(
        run(&source, BTreeMap::new(), false).unwrap()["records"],
        json!([{"export": "x".repeat(1024)}])
    );
    let source = format!(
        "{PREAMBLE}\n{} = invocation_proxy({{}}, handler, on_export = exported)\nvalue = 7",
        "x".repeat(1025)
    );
    let error = run(&source, BTreeMap::new(), true).unwrap_err();
    assert!(error.contains("export name exceeds 1024 bytes"), "{error}");
    let assignments = "alias = proxy\n".repeat(28000);
    let source = format!("{PREAMBLE}\ndef quiet(name):\n    pass\nproxy = invocation_proxy({{}}, handler, on_export = quiet)\nvalue = 7\n{assignments}");
    let error = run(&source, BTreeMap::new(), true).unwrap_err();
    assert!(error.contains("JSON size exceeds limit"), "{error}");
}
