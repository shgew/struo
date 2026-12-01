use std::fmt;

use allocative::Allocative;
use anyhow::{ensure, Context};
use starlark::environment::{GlobalsBuilder, Methods, MethodsBuilder};
use starlark::eval::Evaluator;
use starlark::values::dict::{AllocDict, DictRef};
use starlark::values::{
    starlark_value, Coerce, Freeze, Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic,
    StarlarkValue, Trace, Value, ValueLike,
};
use starlark::{starlark_complex_value, starlark_module};

const MAX_VALUES: usize = 256;
const MAX_KEY_BYTES: usize = 1024;

#[derive(
    Debug, Coerce, Trace, Freeze, ProvidesStaticType, NoSerialize, Allocative, StarlarkPagablePanic,
)]
#[repr(C)]
struct OpaqueLookupGen<V> {
    values: V,
}

starlark_complex_value!(OpaqueLookup);

impl<V> fmt::Display for OpaqueLookupGen<V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("opaque_lookup(...)")
    }
}

fn runtime_error(message: &str) -> starlark::Error {
    starlark::Error::new_kind(starlark::ErrorKind::Value(anyhow::anyhow!("{message}")))
}

impl<'v, V: ValueLike<'v>> OpaqueLookupGen<V> {
    fn lookup(&self, key: Value<'v>) -> starlark::Result<Option<Value<'v>>> {
        let key = key
            .unpack_str()
            .ok_or_else(|| runtime_error("opaque_lookup keys must be strings"))?;
        if key.len() > MAX_KEY_BYTES {
            return Err(runtime_error("opaque_lookup key exceeds 1024 bytes"));
        }
        Ok(DictRef::from_value(self.values.to_value())
            .expect("opaque lookup values are a dictionary")
            .get_str(key))
    }
}

#[starlark_module]
fn lookup_methods(builder: &mut MethodsBuilder) {
    fn get<'v>(
        this: Value<'v>,
        key: Value<'v>,
        default: Option<Value<'v>>,
    ) -> starlark::Result<Value<'v>> {
        let lookup = OpaqueLookup::from_value(this)
            .ok_or_else(|| runtime_error("expected an opaque_lookup"))?;
        Ok(lookup
            .lookup(key)?
            .unwrap_or_else(|| default.unwrap_or_else(Value::new_none)))
    }
}

starlark::methods_static!(LOOKUP_METHODS = lookup_methods);

#[starlark_value(type = "opaque_lookup")]
impl<'v, V: ValueLike<'v>> StarlarkValue<'v> for OpaqueLookupGen<V>
where
    Self: ProvidesStaticType<'v>,
{
    fn get_methods() -> Option<&'static Methods> {
        Some(LOOKUP_METHODS.methods())
    }

    fn to_bool(&self) -> bool {
        true
    }

    fn at(&self, key: Value<'v>, _heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        self.lookup(key)?
            .ok_or_else(|| runtime_error("opaque_lookup key was not found"))
    }

    fn is_in(&self, key: Value<'v>) -> starlark::Result<bool> {
        Ok(self.lookup(key)?.is_some())
    }
}

#[starlark_module]
pub(super) fn globals(builder: &mut GlobalsBuilder) {
    fn opaque_lookup<'v>(
        values: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let values =
            DictRef::from_value(values).context("opaque_lookup values must be a dictionary")?;
        if values.len() <= MAX_VALUES {
            for (key, _) in values.iter() {
                ensure!(
                    key.unpack_str().is_some(),
                    "opaque_lookup keys must be strings"
                );
            }
        }
        let recording = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<super::Recording>())
            .context("opaque_lookup requires an isolated evaluation")?;
        let mut state = recording.0.borrow_mut();
        let admission = (|| -> anyhow::Result<()> {
            ensure!(
                values.len() <= MAX_VALUES,
                "opaque_lookup entry count exceeds 256"
            );
            state.budget.charge(16)?;
            for (key, _) in values.iter() {
                let key = key.unpack_str().expect("validated lookup key");
                ensure!(
                    key.len() <= MAX_KEY_BYTES,
                    "opaque_lookup key exceeds 1024 bytes"
                );
                state
                    .budget
                    .charge(key.len().saturating_mul(6).saturating_add(16))?;
            }
            Ok(())
        })();
        if let Err(error) = admission {
            state.failed = true;
            return Err(error);
        }
        Ok(eval.heap().alloc(OpaqueLookupGen {
            values: eval.heap().alloc(AllocDict(values.iter())),
        }))
    }
}
