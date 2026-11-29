use std::fmt;

use allocative::Allocative;
use anyhow::{ensure, Context};
use starlark::environment::GlobalsBuilder;
use starlark::eval::{Arguments, Evaluator};
use starlark::values::dict::{AllocDict, DictRef};
use starlark::values::list::AllocList;
use starlark::values::{
    starlark_value, Coerce, Freeze, Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic,
    StarlarkValue, Trace, Value, ValueLike,
};
use starlark::{starlark_complex_value, starlark_module};

const MAX_FIELDS: usize = 256;
const MAX_ARGUMENTS: usize = 256;
const MAX_NAME_BYTES: usize = 1024;

#[derive(
    Debug, Coerce, Trace, Freeze, ProvidesStaticType, NoSerialize, Allocative, StarlarkPagablePanic,
)]
#[repr(C)]
struct InvocationProxyGen<V> {
    fields: V,
    handler: V,
    on_export: V,
}

starlark_complex_value!(InvocationProxy);

impl<V> fmt::Display for InvocationProxyGen<V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invocation_proxy(...)")
    }
}

#[starlark_value(type = "invocation_proxy")]
impl<'v, V: ValueLike<'v>> StarlarkValue<'v> for InvocationProxyGen<V>
where
    Self: ProvidesStaticType<'v>,
{
    fn export_as(&self, name: &str, eval: &mut Evaluator<'v, '_, '_>) -> starlark::Result<()> {
        let callback = self.on_export.to_value();
        if callback.is_none() {
            return Ok(());
        }
        admit(eval, |budget| {
            ensure!(
                name.len() <= MAX_NAME_BYTES,
                "invocation_proxy export name exceeds 1024 bytes"
            );
            budget.charge(name.len().saturating_mul(6).saturating_add(16))
        })
        .map_err(starlark::Error::new_other)?;
        let name = eval.heap().alloc(name);
        eval.eval_function(callback, &[name], &[])?;
        Ok(())
    }

    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        if let Some(value) = DictRef::from_value(self.fields.to_value())?.get_str(attribute) {
            return Some(value);
        }
        // Attribute lookup cannot return an error; defer oversized-name failure to invocation.
        let name = if attribute.len() <= MAX_NAME_BYTES {
            heap.alloc(attribute)
        } else {
            Value::new_none()
        };
        Some(heap.alloc(InvocationMemberGen {
            name,
            handler: self.handler.to_value(),
        }))
    }

    fn dir_attr(&self) -> Vec<String> {
        DictRef::from_value(self.fields.to_value())
            .expect("proxy fields are a dictionary")
            .iter()
            .map(|(key, _)| {
                key.unpack_str()
                    .expect("field names are strings")
                    .to_owned()
            })
            .collect()
    }
}

#[derive(
    Debug, Coerce, Trace, Freeze, ProvidesStaticType, NoSerialize, Allocative, StarlarkPagablePanic,
)]
#[repr(C)]
struct InvocationMemberGen<V> {
    name: V,
    handler: V,
}

starlark_complex_value!(InvocationMember);

impl<V> fmt::Display for InvocationMemberGen<V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invocation_member(...)")
    }
}

#[starlark_value(type = "invocation_member")]
impl<'v, V: ValueLike<'v>> StarlarkValue<'v> for InvocationMemberGen<V>
where
    Self: ProvidesStaticType<'v>,
{
    fn invoke(
        &self,
        _me: Value<'v>,
        args: &Arguments<'v, '_>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let name = self.name.to_value().unpack_str();
        let count = args.len()?;
        admit(eval, |budget| {
            let name = name.context("invocation_proxy member name exceeds 1024 bytes")?;
            ensure!(
                count <= MAX_ARGUMENTS,
                "invocation_proxy argument count exceeds 256"
            );
            budget.charge(name.len().saturating_mul(6).saturating_add(16))?;
            budget.charge(count.saturating_mul(16))
        })
        .map_err(starlark::Error::new_other)?;
        let positions = args
            .positions(eval.heap())?
            .take(MAX_ARGUMENTS + 1)
            .collect::<Vec<_>>();
        let named = args.names_map()?;
        admit(eval, |budget| {
            ensure!(
                positions.len().saturating_add(named.len()) <= MAX_ARGUMENTS,
                "invocation_proxy argument count exceeds 256"
            );
            for (key, _) in named.iter() {
                ensure!(
                    key.as_str().len() <= MAX_NAME_BYTES,
                    "invocation_proxy keyword name exceeds 1024 bytes"
                );
                budget.charge(key.as_str().len().saturating_mul(6).saturating_add(16))?;
            }
            Ok(())
        })
        .map_err(starlark::Error::new_other)?;
        let positions = eval.heap().alloc(AllocList(positions));
        let named = eval.heap().alloc(AllocDict(
            named.iter().map(|(key, value)| (key.as_str(), *value)),
        ));
        eval.eval_function(
            self.handler.to_value(),
            &[self.name.to_value(), positions, named],
            &[],
        )
    }
}

fn admit<T>(
    eval: &Evaluator<'_, '_, '_>,
    operation: impl FnOnce(&mut super::JsonBudget) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let recording = eval
        .extra
        .and_then(|extra| extra.downcast_ref::<super::Recording>())
        .context("invocation_proxy requires an isolated evaluation")?;
    let mut state = recording.0.borrow_mut();
    let result = operation(&mut state.budget);
    if result.is_err() {
        state.failed = true;
    }
    result
}

#[starlark_module]
pub(super) fn globals(builder: &mut GlobalsBuilder) {
    fn invocation_proxy<'v>(
        fields: Value<'v>,
        handler: Value<'v>,
        #[starlark(require = named)] on_export: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let fields =
            DictRef::from_value(fields).context("invocation_proxy fields must be a dictionary")?;
        ensure!(
            handler.parameters_spec().is_some(),
            "invocation_proxy handler must be a source-defined inner function"
        );
        let on_export = on_export.unwrap_or_else(Value::new_none);
        ensure!(
            on_export.is_none() || on_export.parameters_spec().is_some(),
            "invocation_proxy on_export must be a source-defined inner function or None"
        );
        admit(eval, |budget| {
            ensure!(
                fields.len() <= MAX_FIELDS,
                "invocation_proxy field count exceeds 256"
            );
            budget.charge(32)?;
            for (key, _) in fields.iter() {
                let key = key
                    .unpack_str()
                    .context("invocation_proxy field names must be strings")?;
                ensure!(
                    key.len() <= MAX_NAME_BYTES,
                    "invocation_proxy field name exceeds 1024 bytes"
                );
                budget.charge(key.len().saturating_mul(6).saturating_add(16))?;
            }
            Ok(())
        })?;
        Ok(eval.heap().alloc(InvocationProxyGen {
            fields: eval.heap().alloc(AllocDict(fields.iter())),
            handler,
            on_export,
        }))
    }
}
