use std::fmt;

use allocative::Allocative;
use anyhow::{ensure, Context};
use starlark::collections::StarlarkHasher;
use starlark::environment::GlobalsBuilder;
use starlark::eval::{Arguments, Evaluator};
use starlark::values::dict::{AllocDict, DictRef};
use starlark::values::list::AllocList;
use starlark::values::{
    starlark_value, Coerce, Freeze, Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic,
    StarlarkValue, Trace, Value, ValueLike,
};
use starlark::{starlark_complex_value, starlark_module};

/// A callable whose behavior is a source-defined handler. Equality and hashing
/// use an invocation-unique sequence number, so values stay usable as dictionary
/// keys after freezing and across garbage collection.
#[derive(
    Debug, Coerce, Trace, Freeze, ProvidesStaticType, NoSerialize, Allocative, StarlarkPagablePanic,
)]
#[repr(C)]
struct ApiCallableGen<V> {
    handler: V,
    on_export: V,
    data: V,
    sequence: V,
}

starlark_complex_value!(ApiCallable);

impl<V> fmt::Display for ApiCallableGen<V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("api_callable(...)")
    }
}

#[starlark_value(type = "api_callable")]
impl<'v, V: ValueLike<'v>> StarlarkValue<'v> for ApiCallableGen<V>
where
    Self: ProvidesStaticType<'v>,
{
    fn invoke(
        &self,
        _me: Value<'v>,
        args: &Arguments<'v, '_>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let positions = args.positions(eval.heap())?.collect::<Vec<_>>();
        let named = args.names_map()?;
        let positions = eval.heap().alloc(AllocList(positions));
        let named = eval.heap().alloc(AllocDict(
            named.iter().map(|(key, value)| (key.as_str(), *value)),
        ));
        eval.eval_function(self.handler.to_value(), &[positions, named], &[])
    }

    fn export_as(&self, name: &str, eval: &mut Evaluator<'v, '_, '_>) -> starlark::Result<()> {
        let callback = self.on_export.to_value();
        if callback.is_none() {
            return Ok(());
        }
        let name = eval.heap().alloc(name);
        eval.eval_function(callback, &[name], &[])?;
        Ok(())
    }

    fn write_hash(&self, hasher: &mut StarlarkHasher) -> starlark::Result<()> {
        self.sequence.to_value().write_hash(hasher)
    }

    fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
        Ok(ApiCallable::from_value(other).is_some_and(|other| {
            other
                .sequence
                .to_value()
                .equals(self.sequence.to_value())
                .unwrap_or(false)
        }))
    }
}

/// A readonly record with named fields, optional keyed items, hidden data,
/// optional value identity, display text and deferred `+`/`|` operands.
#[derive(Debug, Coerce, Trace, Freeze, ProvidesStaticType, Allocative, StarlarkPagablePanic)]
#[repr(C)]
struct ApiRecordGen<V> {
    fields: V,
    items: V,
    data: V,
    identity: V,
    text: V,
    operators: V,
    truthy: V,
    structural_equality: V,
}

impl<'v, V: ValueLike<'v>> serde::Serialize for ApiRecordGen<V> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let fields = self.fields.to_value();
        if !fields.is_none() {
            return fields.serialize(serializer);
        }
        let text = self.text.to_value();
        if !text.is_none() {
            return text.serialize(serializer);
        }
        serializer.serialize_unit()
    }
}

starlark_complex_value!(ApiRecord);

impl<V: fmt::Debug> fmt::Display for ApiRecordGen<V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("api_record(...)")
    }
}

fn value_error(message: impl fmt::Display) -> starlark::Error {
    starlark::Error::new_kind(starlark::ErrorKind::Value(anyhow::anyhow!("{message}")))
}

impl<'v, V: ValueLike<'v>> ApiRecordGen<V> {
    fn items(&self) -> starlark::Result<DictRef<'v>> {
        DictRef::from_value(self.items.to_value())
            .ok_or_else(|| value_error("api_record does not support indexing".to_owned()))
    }

    fn operators(&self) -> bool {
        self.operators.to_value().unpack_bool().unwrap_or(false)
    }

    fn structural_equality(&self) -> bool {
        self.structural_equality
            .to_value()
            .unpack_bool()
            .unwrap_or(false)
    }

    fn clone_value(&self, heap: Heap<'v>) -> Value<'v> {
        heap.alloc(ApiRecordGen {
            fields: self.fields.to_value(),
            items: self.items.to_value(),
            data: self.data.to_value(),
            identity: self.identity.to_value(),
            text: self.text.to_value(),
            operators: self.operators.to_value(),
            truthy: self.truthy.to_value(),
            structural_equality: self.structural_equality.to_value(),
        })
    }
}

fn deferred<'v>(operator: &str, operands: [Value<'v>; 2], heap: Heap<'v>) -> Value<'v> {
    let data = heap.alloc(AllocDict([
        ("operator", heap.alloc(operator)),
        ("operands", heap.alloc(AllocList(operands))),
    ]));
    heap.alloc(ApiRecordGen {
        fields: heap.alloc(AllocDict::EMPTY),
        items: Value::new_none(),
        data,
        identity: Value::new_none(),
        text: Value::new_none(),
        operators: Value::new_bool(true),
        truthy: Value::new_bool(true),
        structural_equality: Value::new_bool(false),
    })
}

#[starlark_value(type = "api_record")]
impl<'v, V: ValueLike<'v>> StarlarkValue<'v> for ApiRecordGen<V>
where
    Self: ProvidesStaticType<'v>,
{
    fn collect_repr(&self, collector: &mut String) {
        match self.text.to_value().unpack_str() {
            Some(text) => collector.push_str(text),
            None => collector.push_str("api_record(...)"),
        }
    }

    fn get_attr(&self, attribute: &str, _heap: Heap<'v>) -> Option<Value<'v>> {
        DictRef::from_value(self.fields.to_value())?.get_str(attribute)
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        DictRef::from_value(self.fields.to_value())
            .is_some_and(|fields| fields.get_str(attribute).is_some())
    }

    fn dir_attr(&self) -> Vec<String> {
        DictRef::from_value(self.fields.to_value()).map_or_else(Vec::new, |fields| {
            fields
                .iter()
                .filter_map(|(key, _)| key.unpack_str().map(str::to_owned))
                .collect()
        })
    }

    fn at(&self, key: Value<'v>, _heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        self.items()?.get(key)?.ok_or_else(|| {
            value_error(format!(
                "{} has no item {}",
                self.text_or_type(),
                key.to_repr()
            ))
        })
    }

    fn is_in(&self, key: Value<'v>) -> starlark::Result<bool> {
        Ok(self.items()?.get(key)?.is_some())
    }

    fn to_bool(&self) -> bool {
        self.truthy.to_value().unpack_bool().unwrap_or(true)
    }

    fn write_hash(&self, hasher: &mut StarlarkHasher) -> starlark::Result<()> {
        let identity = self.identity.to_value();
        if !identity.is_none() {
            return identity.write_hash(hasher);
        }
        if self
            .structural_equality
            .to_value()
            .unpack_bool()
            .unwrap_or(false)
        {
            hash_structural_value(self.fields.to_value(), hasher);
            return Ok(());
        }
        Err(value_error(
            "api_record without identity is not hashable".to_owned(),
        ))
    }

    fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
        let Some(other) = ApiRecord::from_value(other) else {
            return Ok(false);
        };
        let identity = self.identity.to_value();
        if !identity.is_none() {
            return if other.identity.to_value().is_none() {
                Ok(false)
            } else {
                identity.equals(other.identity.to_value())
            };
        }
        if self.structural_equality() && other.structural_equality() {
            return Ok(self.data.to_value().equals(other.data.to_value())?
                && self.fields.to_value().equals(other.fields.to_value())?);
        }
        Ok(false)
    }

    fn compare(&self, other: Value<'v>) -> starlark::Result<std::cmp::Ordering> {
        let identity = self.identity.to_value();
        match ApiRecord::from_value(other) {
            Some(other) if !identity.is_none() && !other.identity.to_value().is_none() => {
                identity.compare(other.identity.to_value())
            }
            _ => Err(value_error(format!(
                "`{}` and `{}` cannot be ordered",
                self.text_or_type(),
                other.to_repr()
            ))),
        }
    }

    fn add(&self, rhs: Value<'v>, heap: Heap<'v>) -> Option<starlark::Result<Value<'v>>> {
        self.operators()
            .then(|| Ok(deferred("+", [self.clone_value(heap), rhs], heap)))
    }

    fn radd(&self, lhs: Value<'v>, heap: Heap<'v>) -> Option<starlark::Result<Value<'v>>> {
        self.operators()
            .then(|| Ok(deferred("+", [lhs, self.clone_value(heap)], heap)))
    }

    fn bit_or(&self, other: Value<'v>, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        if !self.operators() {
            return Err(value_error("api_record does not support `|`".to_owned()));
        }
        Ok(deferred("|", [self.clone_value(heap), other], heap))
    }
}

fn hash_structural_value(value: Value<'_>, hasher: &mut StarlarkHasher) {
    use std::hash::Hash;
    if value.write_hash(hasher).is_ok() {
        return;
    }
    if let Some(list) = starlark::values::list::ListRef::from_value(value) {
        0x4c_u8.hash(hasher);
        list.len().hash(hasher);
        for item in list.iter() {
            hash_structural_value(item, hasher);
        }
        return;
    }
    if let Some(dict) = DictRef::from_value(value) {
        0x44_u8.hash(hasher);
        dict.len().hash(hasher);
        for (k, v) in dict.iter() {
            hash_structural_value(k, hasher);
            hash_structural_value(v, hasher);
        }
        return;
    }
    value.to_repr().hash(hasher);
}

impl<'v, V: ValueLike<'v>> ApiRecordGen<V> {
    fn text_or_type(&self) -> String {
        self.text
            .to_value()
            .unpack_str()
            .map_or_else(|| "api_record".to_owned(), str::to_owned)
    }
}

#[starlark_module]
pub(super) fn globals(builder: &mut GlobalsBuilder) {
    /// A callable value. Calls run `handler(args, kwargs)`; module-level
    /// assignment calls `on_export(name)`. `api_data(value)` returns `data`.
    fn api_callable<'v>(
        handler: Value<'v>,
        #[starlark(require = named)] data: Option<Value<'v>>,
        #[starlark(require = named)] on_export: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        ensure!(
            handler.parameters_spec().is_some(),
            "api_callable handler must be a source-defined function"
        );
        let on_export = on_export.unwrap_or_else(Value::new_none);
        ensure!(
            on_export.is_none() || on_export.parameters_spec().is_some(),
            "api_callable on_export must be a source-defined function or None"
        );
        let recording = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<super::Recording>())
            .context("api_callable requires an isolated evaluation")?;
        let sequence = {
            let mut state = recording.0.borrow_mut();
            state.sequence = state
                .sequence
                .checked_add(1)
                .context("api_callable sequence overflow")?;
            state.sequence
        };
        let sequence = eval.heap().alloc(i64::from(sequence));
        Ok(eval.heap().alloc(ApiCallableGen {
            handler,
            on_export,
            data: data.unwrap_or_else(Value::new_none),
            sequence,
        }))
    }

    /// A readonly record. `fields` supplies attributes, `items` supplies
    /// indexing and membership, `identity` defines equality, hashing and
    /// ordering, `text` defines `str` and `repr`, `operators` makes `+` and `|`
    /// return a deferred record whose data is `{operator, operands}`, `truthy`
    /// controls boolean conversion, and `structural_equality` compares records
    /// without identity by their data and fields.
    #[allow(clippy::too_many_arguments)]
    fn api_record<'v>(
        #[starlark(require = named)] fields: Option<Value<'v>>,
        #[starlark(require = named)] items: Option<Value<'v>>,
        #[starlark(require = named)] data: Option<Value<'v>>,
        #[starlark(require = named)] identity: Option<Value<'v>>,
        #[starlark(require = named)] text: Option<Value<'v>>,
        #[starlark(require = named, default = false)] operators: bool,
        #[starlark(require = named, default = true)] truthy: bool,
        #[starlark(require = named, default = false)] structural_equality: bool,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let heap = eval.heap();
        let fields = match fields {
            Some(fields) => {
                let dict = DictRef::from_value(fields)
                    .context("api_record fields must be a dictionary")?;
                for (key, _) in dict.iter() {
                    ensure!(
                        key.unpack_str().is_some(),
                        "api_record field names must be strings"
                    );
                }
                fields
            }
            None => heap.alloc(AllocDict::EMPTY),
        };
        let items = items.unwrap_or_else(Value::new_none);
        ensure!(
            items.is_none() || DictRef::from_value(items).is_some(),
            "api_record items must be a dictionary or None"
        );
        let identity = identity.unwrap_or_else(Value::new_none);
        if !identity.is_none() {
            identity.get_hashed().map_err(|error| {
                anyhow::anyhow!("api_record identity must be hashable: {error}")
            })?;
        }
        let text = text.unwrap_or_else(Value::new_none);
        ensure!(
            text.is_none() || text.unpack_str().is_some(),
            "api_record text must be a string or None"
        );
        Ok(heap.alloc(ApiRecordGen {
            fields,
            items,
            data: data.unwrap_or_else(Value::new_none),
            identity,
            text,
            operators: Value::new_bool(operators),
            truthy: Value::new_bool(truthy),
            structural_equality: Value::new_bool(structural_equality),
        }))
    }

    /// The hidden data of an `api_callable` or `api_record`, or `None` for
    /// any other value.
    #[allow(clippy::unnecessary_wraps)]
    fn api_data<'v>(value: Value<'v>) -> starlark::Result<Value<'v>> {
        Ok(ApiCallable::from_value(value)
            .map(|callable| callable.data.to_value())
            .or_else(|| ApiRecord::from_value(value).map(|record| record.data.to_value()))
            .unwrap_or_else(Value::new_none))
    }

    /// Parameter metadata for a Starlark callable: `{"names": [...], "has_kwargs": bool}`,
    /// or `None` when `value` has no introspectable parameter specification.
    #[allow(clippy::unnecessary_wraps)]
    fn api_callable_parameters<'v>(
        value: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let Some(spec) = value.parameters_spec() else {
            return Ok(Value::new_none());
        };
        let doc = spec.documentation(
            vec![starlark::typing::Ty::any(); spec.len()],
            std::collections::HashMap::new(),
        );
        let heap = eval.heap();
        let names: Vec<Value<'v>> = doc
            .pos_only
            .iter()
            .chain(doc.pos_or_named.iter())
            .chain(doc.named_only.iter())
            .map(|param| heap.alloc_str(&param.name).to_value())
            .collect();
        Ok(heap.alloc(starlark::values::dict::AllocDict([
            ("names", heap.alloc(names)),
            ("has_kwargs", Value::new_bool(doc.kwargs.is_some())),
        ])))
    }
}
