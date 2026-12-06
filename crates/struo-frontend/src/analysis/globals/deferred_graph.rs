use std::sync::Arc;

use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::AllocDict;
use starlark::values::Value;

use crate::analysis::store::with_store_mut;
use crate::analysis::values::{exact_json, json_to_value};

#[starlark_module]
pub(super) fn deferred_graph_globals(builder: &mut GlobalsBuilder) {
    #[allow(clippy::too_many_arguments)]
    fn defer_graph<'v>(
        #[starlark(require = named)] key: &str,
        #[starlark(require = named)] after: Value<'v>,
        #[starlark(require = named, default = false)] after_any: bool,
        #[starlark(require = named)] implementation: &str,
        #[starlark(require = named)] promises: Value<'v>,
        #[starlark(require = named)] args: Option<Value<'v>>,
        #[starlark(require = named)] read: Option<Value<'v>>,
        #[starlark(require = named)] selectors: Option<Value<'v>>,
        #[starlark(require = named)] build_deps: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let value = serde_json::json!({
            "key": key,
            "after": after.to_json_value()?,
            "after_any": after_any,
            "implementation": implementation,
            "promises": promises.to_json_value()?,
            "read": read.map(starlark::values::Value::to_json_value).transpose()?.unwrap_or_else(|| serde_json::json!({})),
            "selectors": selectors.map(starlark::values::Value::to_json_value).transpose()?.unwrap_or_else(|| serde_json::json!({})),
            "build_deps": build_deps.map(starlark::values::Value::to_json_value).transpose()?.unwrap_or_else(|| serde_json::json!({})),
        });
        let mut request: crate::deferred_graph::DeferredGraph = serde_json::from_value(value)?;
        request.normalize_selectors()?;
        let fields = serde_json::to_value(&request)?;
        let arguments = Arc::new(args.map(exact_json).transpose()?.unwrap_or_default());
        let heap = eval.heap();
        let members = fields
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, field)| {
                let field = if name == "args" { &*arguments } else { field };
                (name.as_str(), json_to_value(heap, field))
            })
            .collect::<Vec<_>>();
        let declaration = heap.alloc(AllocDict(members));
        with_store_mut(|store| {
            if let Some(store) = store.filter(|store| store.graph_expansion) {
                store.captured_arguments.push((request.key, arguments));
            }
        });
        Ok(declaration)
    }
}
