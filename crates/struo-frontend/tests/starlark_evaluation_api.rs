use serde_json::{json, Value as Json};
use starlark::environment::Module;
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect};
use struo_frontend::analysis::globals_for_prelude;

fn run(call: &str) -> Result<Json, String> {
    let outer = format!("result = {call}");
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

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}

const API: &str = r#"
def _provider_call(args, kwargs):
    return api_record(fields = kwargs, data = "instance")

def _named(name):
    record_intent({"export": name, "where": evaluation_stack()["module"]})

def provider():
    return api_callable(_provider_call, data = "provider", on_export = _named)

SharedInfo = provider()

def where():
    return evaluation_stack()
"#;

#[test]
fn api_bindings_keep_one_identity_in_every_module() {
    let modules = json!({
        "a.bzl": "AInfo = provider()\nfrom_a = SharedInfo\nkeys = {SharedInfo: 1, AInfo: 2}",
    });
    let source = r#"
load("a.bzl", "from_a", "keys", "AInfo")
same = from_a == SharedInfo
lookup = [keys[SharedInfo], keys[AInfo]]
distinct = AInfo != SharedInfo
instance = AInfo(value = 3)
value = [same, lookup, distinct, instance.value, api_data(AInfo), api_data(instance), api_data(1)]
"#;
    let result = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {modules}, api = {}, recording = True)",
        quoted(source),
        quoted(API),
    ))
    .unwrap();
    assert_eq!(
        result["exports"]["value"],
        json!([true, [1, 2], true, 3, "provider", "instance", null])
    );
    assert_eq!(
        result["records"],
        json!([
            {"export": "SharedInfo", "where": "<api>"},
            {"export": "AInfo", "where": "a.bzl"},
            {"export": "from_a", "where": "a.bzl"},
        ])
    );
}

#[test]
fn evaluation_stack_reports_the_evaluating_module_and_caller_frames() {
    let modules = json!({"macro.bzl": "def call():\n    return where()\n"});
    let source = "load(\"macro.bzl\", \"call\")\nvalue = call()";
    let result = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {modules}, api = {}, recording = True)",
        quoted(source),
        quoted(API),
    ))
    .unwrap();
    let result = &result["exports"];
    assert_eq!(result["value"]["module"], "<source>");
    let frames = result["value"]["frames"].as_array().unwrap();
    assert_eq!(frames.first().unwrap(), "<source>");
    assert!(frames.contains(&json!("macro.bzl")), "{frames:?}");
    assert_eq!(frames.last().unwrap(), "<api>");
}

#[test]
fn api_records_index_compare_by_identity_and_defer_operators() {
    let source = r#"
key = api_callable(lambda args, kwargs: None)
other = api_callable(lambda args, kwargs: None)
target = api_record(fields = {"label": "//a"}, items = {key: "found"}, text = "<target //a>")
left = api_record(identity = ("file", "a"), text = "a")
right = api_record(identity = ("file", "a"))
plain = api_record()
selected = api_record(data = {"select": 1}, operators = True)
joined = ["x"] + selected + ["y"]
merged = selected | {"k": "v"}
value = [
    target[key], key in target, other in target, target.label, str(target), hasattr(target, "missing"),
    left == right, {left: 1}[right], plain == api_record(),
    api_data(joined)["operator"], api_data(api_data(joined)["operands"][0])["operands"][0],
    api_data(joined)["operands"][1], api_data(merged)["operator"], str(left),
    [str(item) for item in sorted([api_record(identity = 2, text = "b"), api_record(identity = 1, text = "a")])],
]
"#;
    let result = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {{}})",
        quoted(source),
    ))
    .unwrap();
    assert_eq!(
        result["value"],
        json!([
            "found",
            true,
            false,
            "//a",
            "<target //a>",
            false,
            true,
            1,
            false,
            "+",
            ["x"],
            ["y"],
            "|",
            "a",
            ["a", "b"]
        ])
    );
    let unhashable = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [], modules = {{}})",
        quoted("x = {api_record(): 1}"),
    ))
    .unwrap_err();
    assert!(unhashable.contains("not hashable"), "{unhashable}");
}

#[test]
fn limits_raise_budgets_within_ceilings_and_keyword_only_is_opt_in() {
    let looping = "value = len([i for i in range(2000000)])";
    let exhausted = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {{}})",
        quoted(looping),
    ))
    .unwrap_err();
    assert!(
        exhausted.contains("budget") || exhausted.contains("tick"),
        "{exhausted}"
    );
    let raised = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {{}}, limits = {{\"ticks\": 50000000, \"heap_bytes\": 268435456}})",
        quoted(looping),
    ))
    .unwrap();
    assert_eq!(raised["value"], 2_000_000);
    let ceiling = run(
        "evaluate_starlark(\"\", bindings = {}, exports = [], modules = {}, limits = {\"modules\": 16385})",
    )
    .unwrap_err();
    assert!(ceiling.contains("exceeds 16384"), "{ceiling}");
    let unknown = run(
        "evaluate_starlark(\"\", bindings = {}, exports = [], modules = {}, limits = {\"threads\": 1})",
    )
    .unwrap_err();
    assert!(unknown.contains("unknown limit"), "{unknown}");
    let keyword_only = "def f(*, a):\n    return a\nvalue = f(a = 1)";
    assert!(run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {{}})",
        quoted(keyword_only),
    ))
    .is_err());
    let allowed = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {{}}, keyword_only_arguments = True)",
        quoted(keyword_only),
    ))
    .unwrap();
    assert_eq!(allowed["value"], 1);
}

#[test]
fn loaded_symbol_reads_private_bindings_of_evaluated_modules_only() {
    let modules = json!({"m.bzl": "_hidden = 41\nshown = 1\nmarker = True"});
    let source = r#"
load("m.bzl", "marker")
value = [loaded_symbol("m.bzl", "_hidden") + 1, loaded_symbol("m.bzl", "absent")]
"#;
    let result = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {modules})",
        quoted(source),
    ))
    .unwrap();
    assert_eq!(result["value"], json!([42, null]));
    let unevaluated = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [], modules = {modules})",
        quoted("x = loaded_symbol(\"m.bzl\", \"shown\")"),
    ))
    .unwrap_err();
    assert!(
        unevaluated.contains("has not been evaluated"),
        "{unevaluated}"
    );
}

#[test]
fn limits_accept_integers_beyond_32_bits() {
    let result = run(
        "evaluate_starlark(\"value = 1\", bindings = {}, exports = [\"value\"], modules = {}, limits = {\"heap_bytes\": 3221225472})",
    )
    .unwrap();
    assert_eq!(result["value"], 1);
}

#[test]
fn top_level_statements_json_set_truthy_and_structural_equality_work() {
    let source = r#"
load("m.bzl", "val")
items = []
for i in range(3):
    if i != 1:
        items.append(i)
a = api_record(fields = {"xs": [1, 2]}, data = "p", structural_equality = True)
b = api_record(fields = {"xs": [1, 2]}, data = "p", structural_equality = True)
c = api_record(fields = {"xs": [1, 3]}, data = "p", structural_equality = True)
empty = api_record(truthy = False)
encoded = json.encode({"items": items, "val": val})
decoded = json.decode(encoded)
value = [
    items,
    a == b,
    a == c,
    bool(empty),
    bool(a),
    decoded["items"],
    len(set([1, 2, 1])),
]
"#;
    let modules = json!({"m.bzl": "def f(*, x):\n    return x\nval = f(x = 7)\n"});
    let loads = run(&format!(
        "starlark_loads({}, keyword_only_arguments = True, top_level_statements = True)",
        quoted(source),
    ))
    .unwrap();
    assert_eq!(loads, json!(["m.bzl"]));
    let result = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {modules}, keyword_only_arguments = True, top_level_statements = True)",
        quoted(source),
    ))
    .unwrap();
    assert_eq!(
        result["value"],
        json!([[0, 2], true, false, false, true, [0, 2], 2])
    );
}

#[test]
fn api_callable_parameters_recorded_intents_filter_and_json_encode_work() {
    let source = r#"
def plain(a, b = 1, *args, kw_only = 2, **kwargs):
    return (a, b, args, kw_only, kwargs)

def positional(x, y):
    return x + y

record_intent({"kind": "target", "pkg": "a", "name": "t1"})
record_intent({"kind": "other", "pkg": "a", "name": "x"})
record_intent({"kind": "target", "pkg": "b", "name": "t2"})
record_intent({"kind": "target", "pkg": "a", "name": "t3"})

plain_params = api_callable_parameters(plain)
pos_params = api_callable_parameters(positional)
non_callable = api_callable_parameters(123)
all_intents = recorded_intents()
pkg_a_targets = recorded_intents(match_fields = {"kind": "target", "pkg": "a"})
no_match = recorded_intents(match_fields = {"kind": "missing"})
value = {
    "plain": plain_params,
    "pos": pos_params,
    "non_callable": non_callable,
    "all_count": len(all_intents),
    "pkg_a": [item["name"] for item in pkg_a_targets],
    "no_match": no_match,
}
"#;
    let result = run(&format!(
        "evaluate_starlark({}, bindings = {{}}, exports = [\"value\"], modules = {{}}, recording = True, keyword_only_arguments = True)",
        quoted(source),
    ))
    .unwrap();
    let v = &result["exports"]["value"];
    assert_eq!(
        v["plain"],
        json!({"names": ["a", "b", "kw_only"], "has_kwargs": true})
    );
    assert_eq!(v["pos"], json!({"names": ["x", "y"], "has_kwargs": false}));
    assert_eq!(v["non_callable"], json!(null));
    assert_eq!(v["all_count"], json!(4));
    assert_eq!(v["pkg_a"], json!(["t1", "t3"]));
    assert_eq!(v["no_match"], json!([]));

    let encoded = run(
        r#"json_encode({"b": [1, True, False, None, "a\"b\\c\n\t\r\u0008\u000c"], "a": {"z": 2, "a": 1}})"#,
    )
    .unwrap();
    assert_eq!(
        encoded,
        json!(r#"{"a":{"a":1,"z":2},"b":[1,true,false,null,"a\"b\\c\n\t\r\b\f"]}"#)
    );

    let bad_key = run("json_encode({1: 'x'})").unwrap_err();
    assert!(bad_key.contains("string"), "{bad_key}");
    let bad_val = run("json_encode(lambda x: x)").unwrap_err();
    assert!(bad_val.contains("json_encode"), "{bad_val}");
}
