use serde_json::Value as JsonValue;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::TupleRef;
use starlark::values::Value;

use super::MAX_JSON_DEPTH;

/// The JSON `Value::to_json_value` produces, built by walking lists, tuples
/// and string-keyed dictionaries directly. Every other value, and anything
/// nested past the depth limit, goes through `to_json_value` itself, so the
/// result and the errors are the same.
pub(in crate::analysis) fn exact_json(value: Value<'_>) -> anyhow::Result<JsonValue> {
    exact_json_at(value, 0)
}

fn exact_json_at(value: Value<'_>, depth: usize) -> anyhow::Result<JsonValue> {
    if value.is_none() {
        return Ok(JsonValue::Null);
    }
    if let Some(boolean) = value.unpack_bool() {
        return Ok(JsonValue::Bool(boolean));
    }
    if let Some(integer) = value.unpack_i32() {
        return Ok(JsonValue::Number(integer.into()));
    }
    if let Some(string) = value.unpack_str() {
        return Ok(JsonValue::String(string.to_owned()));
    }
    if depth >= MAX_JSON_DEPTH {
        return value.to_json_value();
    }
    if let Some(list) = ListRef::from_value(value) {
        return sequence(list.iter(), depth);
    }
    if let Some(tuple) = TupleRef::from_value(value) {
        return sequence(tuple.iter(), depth);
    }
    if let Some(dict) = DictRef::from_value(value) {
        let mut map = serde_json::Map::new();
        for (key, child) in dict.iter() {
            let Some(key) = key.unpack_str() else {
                return value.to_json_value();
            };
            map.insert(key.to_owned(), exact_json_at(child, depth + 1)?);
        }
        return Ok(JsonValue::Object(map));
    }
    value.to_json_value()
}

fn sequence<'v>(items: impl Iterator<Item = Value<'v>>, depth: usize) -> anyhow::Result<JsonValue> {
    items
        .map(|item| exact_json_at(item, depth + 1))
        .collect::<anyhow::Result<Vec<_>>>()
        .map(JsonValue::Array)
}

#[cfg(test)]
mod tests {
    use starlark::environment::{Globals, Module};
    use starlark::eval::Evaluator;
    use starlark::syntax::{AstModule, Dialect};

    use super::*;

    fn both(source: &str) -> (Result<JsonValue, String>, Result<JsonValue, String>) {
        Module::with_temp_heap(|module| {
            let ast =
                AstModule::parse("exact_json.star", source.to_owned(), &Dialect::Extended).unwrap();
            let mut eval = Evaluator::new(&module);
            let value = eval.eval_module(ast, &Globals::standard()).unwrap();
            let fast = exact_json(value).map_err(|error| error.to_string());
            let reference = value.to_json_value().map_err(|error| error.to_string());
            anyhow::Ok((fast, reference))
        })
        .unwrap()
    }

    #[test]
    fn matches_to_json_value_for_plain_and_unusual_values() {
        for source in [
            r#"{"b": [1, (2, "x"), None, True], "a": {"nested": {"é": 1.5}}, "big": 1 << 40}"#,
            r#"{1: "integer key", "text": [{}, [], ()]}"#,
            r#"[{"deep": [[[[(1, [2, {"leaf": "x"}])]]]]}]"#,
            r#""text""#,
            "-7",
        ] {
            let (fast, reference) = both(source);
            assert!(reference.is_ok(), "{source}: {reference:?}");
            assert_eq!(fast, reference, "{source}");
        }
    }

    #[test]
    fn reports_the_same_error_for_values_json_cannot_hold() {
        for source in [
            r#"{"callback": len}"#,
            r"[{None: 1}]",
            r#"[(1, {"x": len})]"#,
        ] {
            let (fast, reference) = both(source);
            assert!(reference.is_err(), "{source}: {reference:?}");
            assert_eq!(fast, reference, "{source}");
        }
    }

    #[test]
    fn a_value_that_contains_itself_is_an_error_instead_of_endless_recursion() {
        let (fast, reference) = both("x = [1]\nx.append({\"again\": x})\nx");
        assert!(reference.is_err(), "{reference:?}");
        assert!(fast.is_err(), "{fast:?}");
    }
}
