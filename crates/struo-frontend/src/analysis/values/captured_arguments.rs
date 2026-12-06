use std::sync::Arc;

use serde_json::Value as JsonValue;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::Value;

use super::{value_to_json, value_to_json_at, MAX_JSON_DEPTH};

const DEFERRED: &str = "deferred";
const ARGUMENTS: &str = "args";

/// A callback's return value as JSON. A request in its `deferred` list whose
/// arguments still equal what `defer_graph` captured for its key is left
/// without `args`, and its captured arguments are returned with its position
/// in that list. Arguments changed since then are converted as usual.
pub(in crate::analysis) fn split_captured_arguments(
    returned: Value<'_>,
    captured: &[(String, Arc<JsonValue>)],
) -> (JsonValue, Vec<(usize, Arc<JsonValue>)>) {
    let requests = DictRef::from_value(returned)
        .filter(|_| !captured.is_empty())
        .and_then(|dict| Some((ListRef::from_value(dict.get_str(DEFERRED)?)?, dict)));
    let Some((requests, dict)) = requests else {
        return (value_to_json(returned), Vec::new());
    };
    let mut reused = Vec::new();
    let mut members = serde_json::Map::new();
    for (key, member) in dict.iter() {
        let Some(key) = key.unpack_str() else {
            continue;
        };
        let member = if key == DEFERRED {
            JsonValue::Array(
                requests
                    .iter()
                    .enumerate()
                    .map(
                        |(index, request)| match unchanged_request(request, captured) {
                            Some((request, arguments)) => {
                                reused.push((index, arguments));
                                request
                            }
                            None => value_to_json_at(request, 2),
                        },
                    )
                    .collect(),
            )
        } else {
            value_to_json_at(member, 1)
        };
        members.insert(key.to_owned(), member);
    }
    (JsonValue::Object(members), reused)
}

fn unchanged_request(
    request: Value<'_>,
    captured: &[(String, Arc<JsonValue>)],
) -> Option<(JsonValue, Arc<JsonValue>)> {
    let dict = DictRef::from_value(request)?;
    let key = dict.get_str("key")?.unpack_str()?;
    let arguments = dict.get_str(ARGUMENTS)?;
    let (_, arguments) = captured
        .iter()
        .find(|(known, json)| known == key && unchanged(arguments, json, 3))?;
    let members = dict
        .iter()
        .filter_map(|(name, member)| {
            let name = name.unpack_str()?;
            (name != ARGUMENTS).then(|| (name.to_owned(), value_to_json_at(member, 3)))
        })
        .collect();
    Some((JsonValue::Object(members), Arc::clone(arguments)))
}

/// Whether `value_to_json_at(value, depth)` is `json`. Anything this cannot
/// tell cheaply counts as changed.
fn unchanged(value: Value<'_>, json: &JsonValue, depth: usize) -> bool {
    if depth >= MAX_JSON_DEPTH {
        return false;
    }
    match json {
        JsonValue::Null => value.is_none(),
        JsonValue::Bool(boolean) => value.unpack_bool() == Some(*boolean),
        JsonValue::Number(number) => value
            .unpack_i32()
            .is_some_and(|integer| number.as_i64() == Some(i64::from(integer))),
        JsonValue::String(text) => value.unpack_str() == Some(text.as_str()),
        JsonValue::Array(items) => ListRef::from_value(value).is_some_and(|list| {
            list.len() == items.len()
                && list
                    .iter()
                    .zip(items)
                    .all(|(item, json)| unchanged(item, json, depth + 1))
        }),
        JsonValue::Object(members) => DictRef::from_value(value).is_some_and(|dict| {
            dict.len() == members.len()
                && dict.iter().all(|(key, member)| {
                    key.unpack_str()
                        .and_then(|key| members.get(key))
                        .is_some_and(|json| unchanged(member, json, depth + 1))
                })
        }),
    }
}
