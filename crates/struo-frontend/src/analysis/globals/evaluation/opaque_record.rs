use std::fmt;

use allocative::Allocative;
use anyhow::{ensure, Context};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::values::dict::{AllocDict, DictRef};
use starlark::values::{
    starlark_value, Coerce, Freeze, Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic,
    StarlarkValue, Trace, Value, ValueLike,
};
use starlark::{starlark_complex_value, starlark_module};

#[derive(
    Debug, Coerce, Trace, Freeze, ProvidesStaticType, NoSerialize, Allocative, StarlarkPagablePanic,
)]
#[repr(C)]
struct OpaqueRecordGen<V> {
    fields: V,
}

starlark_complex_value!(OpaqueRecord);

impl<V> fmt::Display for OpaqueRecordGen<V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("opaque_record(...)")
    }
}

#[starlark_value(type = "opaque_record")]
impl<'v, V: ValueLike<'v>> StarlarkValue<'v> for OpaqueRecordGen<V>
where
    Self: ProvidesStaticType<'v>,
{
    fn get_attr(&self, attribute: &str, _heap: Heap<'v>) -> Option<Value<'v>> {
        DictRef::from_value(self.fields.to_value())?.get_str(attribute)
    }

    fn dir_attr(&self) -> Vec<String> {
        DictRef::from_value(self.fields.to_value())
            .expect("opaque record fields are a dictionary")
            .iter()
            .map(|(key, _)| {
                key.unpack_str()
                    .expect("field names are strings")
                    .to_owned()
            })
            .collect()
    }
}

#[starlark_module]
pub(super) fn globals(builder: &mut GlobalsBuilder) {
    fn opaque_record<'v>(
        fields: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let fields =
            DictRef::from_value(fields).context("opaque_record fields must be a dictionary")?;
        for (key, _) in fields.iter() {
            ensure!(
                key.unpack_str().is_some(),
                "opaque_record field names must be strings"
            );
        }
        let recording = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<super::Recording>())
            .context("opaque_record requires an isolated evaluation")?;
        let mut state = recording.0.borrow_mut();
        let admission = (|| -> anyhow::Result<()> {
            ensure!(fields.len() <= 256, "opaque_record field count exceeds 256");
            state.budget.charge(16)?;
            for (key, _) in fields.iter() {
                let name = key.unpack_str().expect("validated field name");
                state
                    .budget
                    .charge(name.len().saturating_mul(6).saturating_add(16))?;
            }
            Ok(())
        })();
        if let Err(error) = admission {
            state.failed = true;
            return Err(error);
        }
        Ok(eval.heap().alloc(OpaqueRecordGen {
            fields: eval.heap().alloc(AllocDict(fields.iter())),
        }))
    }
}
