use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write;

use anyhow::{anyhow, ensure, Context, Result};
use serde_json::Value as Json;
use starlark::environment::LibraryExtension;
use starlark::environment::{FrozenModule, Globals, GlobalsBuilder, Module};
use starlark::eval::{Evaluator, FileLoader};
use starlark::starlark_module;
use starlark::syntax::{AstModule, Dialect};
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::none::NoneType;
use starlark::values::Value;

use super::super::values::json_to_value;
use super::with_store;

// Starlark value derives register static types and tracing through generated unsafe impls.
#[allow(unsafe_code)]
mod invocation_proxy;
#[allow(unsafe_code)]
mod opaque_lookup;
#[allow(unsafe_code)]
mod opaque_record;

const SOURCE_BYTES: usize = 1024 * 1024;
const JSON_BYTES: usize = 1024 * 1024;
const MODULES: usize = 64;
const LOAD_ALIASES: usize = 16_384;
const LOAD_DEPTH: usize = 32;
const HEAP_BYTES: usize = 16 * 1024 * 1024;
const TICKS: u64 = 1_000_000;
const RESERVATION_BYTES: u64 = 64 * 1024 * 1024;
const ERROR_BYTES: usize = 16 * 1024;

#[starlark_module]
pub(super) fn evaluation_globals(builder: &mut GlobalsBuilder) {
    fn starlark_loads<'v>(
        source: &str,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        ensure!(
            source.len() <= SOURCE_BYTES,
            "starlark_loads: source exceeds 1 MiB"
        );
        let resources = with_store(|store| {
            store.map(|store| std::sync::Arc::clone(&store.host_cache.resources))
        })
        .unwrap_or_else(super::super::resources::analysis_resource_pool);
        let _permit = resources.try_reserve_memory(RESERVATION_BYTES).context(
            "starlark_loads: insufficient available analysis memory (64 mebibytes required)",
        )?;
        let ast = AstModule::parse("<supplied>", source.to_owned(), &Dialect::Standard)
            .map_err(|error| anyhow!("starlark_loads: {error}"))?;
        let loads = ast.loads();
        ensure!(
            loads.len() <= 16_384,
            "starlark_loads: load count exceeds 16384"
        );
        let ids = loads.iter().map(|load| load.module_id).collect::<Vec<_>>();
        Ok(eval.heap().alloc(ids))
    }

    /// Evaluate supplied text with JSON bindings and explicitly supplied loads.
    /// Define declaration functions in `preamble`; outer functions are not accepted.
    /// Only the root receives bindings and preamble; `module_preamble` applies to
    /// supplied loads. Recording uses invocation-local JSON state, not frozen
    /// module state. Limits are best-effort evaluator safeguards, not an
    /// operating-system sandbox for hostile code.
    /// `load_aliases` maps source IDs (root: `<source>`) and literal loads to
    /// supplied module IDs, with exact string lookup and no path interpretation.
    #[allow(clippy::too_many_arguments)]
    fn evaluate_starlark<'v>(
        source: &str,
        #[starlark(require = named)] bindings: Value<'v>,
        #[starlark(require = named)] exports: Value<'v>,
        #[starlark(require = named)] modules: Value<'v>,
        #[starlark(require = named)] load_aliases: Option<Value<'v>>,
        #[starlark(require = named, default = "")] preamble: &str,
        #[starlark(require = named, default = "")] module_preamble: &str,
        #[starlark(require = named, default = false)] capture_errors: bool,
        #[starlark(require = named, default = false)] recording: bool,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let resources = with_store(|store| {
            store.map(|store| std::sync::Arc::clone(&store.host_cache.resources))
        })
        .unwrap_or_else(super::super::resources::analysis_resource_pool);
        // Never wait for admission while the enclosing analysis holds resources.
        let _permit = resources.try_reserve_memory(RESERVATION_BYTES).context(
            "evaluate_starlark: insufficient available analysis memory (64 mebibytes required)",
        )?;
        let mut input_budget = JsonBudget::default();
        let bindings = input_budget.convert(bindings, 0)?;
        let bindings = bindings
            .as_object()
            .context("evaluate_starlark: bindings must be a dictionary")?;
        let exports = ListRef::from_value(exports)
            .context("evaluate_starlark: exports must be a list of strings")?;
        ensure!(
            exports.len() <= 256,
            "evaluate_starlark: export request exceeds limit"
        );
        let exports = exports
            .iter()
            .map(|value| {
                let name = value
                    .unpack_str()
                    .context("evaluate_starlark: export names must be strings")?;
                input_budget.charge(name.len())?;
                Ok(name.to_owned())
            })
            .collect::<Result<Vec<_>>>()?;
        let modules = DictRef::from_value(modules)
            .context("evaluate_starlark: modules must be a dictionary of source strings")?;
        ensure!(
            modules.len() <= MODULES,
            "evaluate_starlark: module count exceeds {MODULES}"
        );
        let mut bytes = source
            .len()
            .checked_add(preamble.len())
            .and_then(|bytes| bytes.checked_add(1))
            .context("evaluate_starlark: source size overflow")?;
        ensure!(
            bytes <= SOURCE_BYTES && module_preamble.len() <= SOURCE_BYTES,
            "evaluate_starlark: source bytes exceed {SOURCE_BYTES}"
        );
        let mut sources = BTreeMap::new();
        for (name, text) in modules.iter() {
            let name = name
                .unpack_str()
                .context("evaluate_starlark: module names must be strings")?;
            let text = text
                .unpack_str()
                .context("evaluate_starlark: module sources must be strings")?;
            ensure!(
                name != "<source>",
                "evaluate_starlark: reserved module name `<source>`"
            );
            bytes = bytes
                .checked_add(name.len())
                .and_then(|bytes| bytes.checked_add(text.len()))
                .and_then(|bytes| bytes.checked_add(module_preamble.len()))
                .and_then(|bytes| bytes.checked_add(1))
                .context("evaluate_starlark: source size overflow")?;
            ensure!(
                bytes <= SOURCE_BYTES,
                "evaluate_starlark: source bytes exceed {SOURCE_BYTES}"
            );
            sources.insert(name.to_owned(), format!("{module_preamble}\n{text}"));
        }
        sources.insert("<source>".to_owned(), format!("{preamble}\n{source}"));
        let mut aliases = BTreeMap::new();
        if let Some(load_aliases) = load_aliases {
            let mapping = DictRef::from_value(load_aliases).context(
                "evaluate_starlark: load_aliases must be a dictionary of string dictionaries",
            )?;
            ensure!(
                mapping.len() <= MODULES + 1,
                "evaluate_starlark: load_aliases source count exceeds 65"
            );
            let mut count = 0usize;
            for (source_id, edges) in mapping.iter() {
                let source_id = source_id
                    .unpack_str()
                    .context("evaluate_starlark: load_aliases source IDs must be strings")?;
                input_budget.charge(source_id.len().saturating_mul(6).saturating_add(8))?;
                ensure!(
                    sources.contains_key(source_id),
                    "evaluate_starlark: load_aliases unknown source `{source_id}`"
                );
                let edges = DictRef::from_value(edges)
                    .context("evaluate_starlark: load_aliases entries must be dictionaries")?;
                count = count.saturating_add(edges.len());
                ensure!(
                    count <= LOAD_ALIASES,
                    "evaluate_starlark: load_aliases count exceeds {LOAD_ALIASES}"
                );
                let mut resolved = BTreeMap::new();
                for (literal, destination) in edges.iter() {
                    let literal = literal
                        .unpack_str()
                        .context("evaluate_starlark: load_aliases literal loads must be strings")?;
                    let destination = destination
                        .unpack_str()
                        .context("evaluate_starlark: load_aliases destinations must be strings")?;
                    input_budget.charge(literal.len().saturating_mul(6).saturating_add(8))?;
                    input_budget.charge(destination.len().saturating_mul(6).saturating_add(8))?;
                    ensure!(
                        destination != "<source>" && sources.contains_key(destination),
                        "evaluate_starlark: load_aliases unknown supplied destination `{destination}`"
                    );
                    resolved.insert(literal.to_owned(), destination.to_owned());
                }
                aliases.insert(source_id.to_owned(), resolved);
            }
        }
        let mut globals = GlobalsBuilder::extended_by(&[LibraryExtension::StructType])
            .with(invocation_proxy::globals)
            .with(opaque_lookup::globals)
            .with(opaque_record::globals);
        if recording {
            globals = globals.with(recording_globals);
        }
        let mut session = Session {
            sources,
            aliases,
            loaded: BTreeMap::new(),
            stack: Vec::new(),
            globals: globals.build(),
            ticks: TICKS,
            heap: HEAP_BYTES,
            capture_errors,
            recording,
            intents: Recording::default(),
        };
        let output = match session.evaluate("<source>", bindings, &exports) {
            Ok(output) => output,
            Err(error) => {
                let Some(error) = error.downcast_ref::<CapturedDependencyError>() else {
                    return Err(error);
                };
                let mut state = session.intents.0.borrow_mut();
                state.budget.charge(64 + error.0.len().saturating_mul(6))?;
                let mut envelope = serde_json::Map::from_iter([
                    ("exports".to_owned(), Json::Object(serde_json::Map::new())),
                    ("error".to_owned(), Json::String(error.0.clone())),
                ]);
                if recording {
                    envelope.insert(
                        "records".to_owned(),
                        Json::Array(std::mem::take(&mut state.records)),
                    );
                }
                Json::Object(envelope)
            }
        };
        Ok(json_to_value(eval.heap(), &output))
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct CapturedDependencyError(String);

struct Session {
    sources: BTreeMap<String, String>,
    aliases: BTreeMap<String, BTreeMap<String, String>>,
    loaded: BTreeMap<String, FrozenModule>,
    stack: Vec<String>,
    globals: Globals,
    ticks: u64,
    heap: usize,
    capture_errors: bool,
    recording: bool,
    intents: Recording,
}

impl FileLoader for Session {
    fn load(&self, path: &str) -> starlark::Result<FrozenModule> {
        let source = self.stack.last().map_or("<source>", String::as_str);
        let destination = self.resolve(source, path);
        self.loaded.get(destination).cloned().ok_or_else(|| {
            starlark::Error::new_other(anyhow!("evaluate_starlark: undeclared module `{path}`"))
        })
    }
}

impl Session {
    fn resolve<'a>(&'a self, source: &str, literal: &'a str) -> &'a str {
        self.aliases
            .get(source)
            .and_then(|edges| edges.get(literal))
            .map_or(literal, String::as_str)
    }

    fn evaluate(
        &mut self,
        name: &str,
        bindings: &serde_json::Map<String, Json>,
        exports: &[String],
    ) -> Result<Json> {
        if self.loaded.contains_key(name) {
            return Ok(Json::Null);
        }
        ensure!(
            !self.stack.iter().any(|entry| entry == name),
            "evaluate_starlark: cyclic load: {} -> {name}",
            self.stack.join(" -> ")
        );
        ensure!(
            self.stack.len() < LOAD_DEPTH,
            "evaluate_starlark: load depth exceeds {LOAD_DEPTH}"
        );
        let source = self
            .sources
            .get(name)
            .with_context(|| format!("evaluate_starlark: undeclared module `{name}`"))?;
        let ast = AstModule::parse(name, source.clone(), &Dialect::Standard)
            .map_err(|error| anyhow!("evaluate_starlark: parse `{name}`: {error}"))?;
        let dependencies = ast
            .loads()
            .iter()
            .map(|load| self.resolve(name, load.module_id).to_owned())
            .collect::<std::collections::BTreeSet<_>>();
        self.stack.push(name.to_owned());
        for dependency in dependencies {
            self.evaluate(&dependency, bindings, &[])?;
        }
        let output = self.evaluate_module(name, bindings, exports, ast)?;
        self.stack.pop();
        Ok(output)
    }

    fn evaluate_module(
        &mut self,
        name: &str,
        bindings: &serde_json::Map<String, Json>,
        exports: &[String],
        ast: AstModule,
    ) -> Result<Json> {
        let (frozen, output, ticks, heap) = Module::with_temp_heap(|module| -> Result<_> {
            if name == "<source>" {
                for (key, value) in bindings {
                    module.set(key, json_to_value(module.heap(), value));
                }
            }
            ensure!(self.ticks > 0, "evaluate_starlark: tick budget exhausted");
            ensure!(self.heap > 0, "evaluate_starlark: heap budget exhausted");
            let mut evaluator = Evaluator::new(&module);
            evaluator.set_loader(self);
            evaluator.extra = Some(&self.intents);
            evaluator.set_max_callstack_size(64)?;
            evaluator.set_max_heap_size(self.heap)?;
            evaluator.set_max_tick_count(self.ticks)?;
            let evaluated = evaluator.eval_module(ast, &self.globals);
            let ticks = evaluator.get_total_tick_count();
            let heap =
                module.heap().peak_allocated_bytes() + module.frozen_heap().allocated_bytes();
            ensure!(
                ticks <= self.ticks,
                "evaluate_starlark: tick budget exhausted"
            );
            ensure!(
                heap <= self.heap,
                "evaluate_starlark: heap budget exhausted"
            );
            if self.intents.0.borrow().failed {
                let mut message = BoundedError(String::new());
                let _ = write!(
                    &mut message,
                    "evaluate_starlark: recording JSON budget or value validation failed"
                );
                if let Err(error) = &evaluated {
                    let _ = write!(&mut message, ": {error}");
                }
                anyhow::bail!(message.0);
            }
            let capture = self.capture_errors && name == "<source>";
            let error = evaluation_error(name, evaluated, self.capture_errors)?;
            if !capture {
                if let Some(error) = &error {
                    return Err(CapturedDependencyError(error.clone()).into());
                }
            }
            let mut state = self.intents.0.borrow_mut();
            let budget = &mut state.budget;
            if capture || (self.recording && name == "<source>") {
                budget.charge(64)?;
                if let Some(error) = &error {
                    budget.charge(error.len().saturating_mul(6))?;
                }
            }
            let mut output = serde_json::Map::new();
            for export in exports {
                let value = match module.get(export) {
                    Some(value) => value,
                    None if capture => continue,
                    None => anyhow::bail!("evaluate_starlark: missing export `{export}`"),
                };
                budget.charge(export.len().saturating_mul(6).saturating_add(4))?;
                output.insert(export.clone(), budget.convert(value, 0)?);
            }
            let records = if self.recording && name == "<source>" {
                Some(std::mem::take(&mut state.records))
            } else {
                None
            };
            drop(state);
            drop(evaluator);
            let frozen =
                if capture && error.is_some() {
                    None
                } else {
                    Some(module.freeze().map_err(|error| {
                        anyhow!("evaluate_starlark: freeze `{name}`: {error:?}")
                    })?)
                };
            let output = if capture || records.is_some() {
                let mut envelope = serde_json::Map::new();
                envelope.insert("exports".to_owned(), Json::Object(output));
                if capture {
                    envelope.insert("error".to_owned(), error.map_or(Json::Null, Json::String));
                }
                if let Some(records) = records {
                    envelope.insert("records".to_owned(), Json::Array(records));
                }
                Json::Object(envelope)
            } else {
                Json::Object(output)
            };
            Ok((frozen, output, ticks, heap))
        })?;
        self.ticks -= ticks;
        self.heap -= heap;
        if let Some(frozen) = frozen {
            self.loaded.insert(name.to_owned(), frozen);
        }
        Ok(output)
    }
}

fn evaluation_error(
    name: &str,
    evaluated: starlark::Result<Value<'_>>,
    capture: bool,
) -> Result<Option<String>> {
    if let Err(error) = &evaluated {
        if capture
            && !matches!(
                error.kind(),
                starlark::ErrorKind::Fail(_)
                    | starlark::ErrorKind::Value(_)
                    | starlark::ErrorKind::Function(_)
                    | starlark::ErrorKind::Native(_)
            )
        {
            anyhow::bail!("evaluate_starlark: evaluation `{name}`: {error}");
        }
    }
    if capture {
        Ok(evaluated.err().map(|error| {
            let mut message = BoundedError(String::new());
            let _ = write!(
                &mut message,
                "evaluate_starlark: evaluation `{name}`: {error}"
            );
            message.0
        }))
    } else {
        evaluated.map_err(|error| anyhow!("evaluate_starlark: evaluation `{name}`: {error}"))?;
        Ok(None)
    }
}

use recording_context::Recording;

// The derive emits the unsafe static-type registration required by Starlark.
#[allow(unsafe_code)]
mod recording_context {
    #[derive(Default, starlark::any::ProvidesStaticType)]
    pub(super) struct Recording(pub(super) super::RefCell<super::RecordingState>);
}

#[derive(Default)]
struct RecordingState {
    budget: JsonBudget,
    records: Vec<Json>,
    record_bytes: usize,
    record_nodes: usize,
    failed: bool,
}

#[starlark_module]
fn recording_globals(builder: &mut GlobalsBuilder) {
    fn record_intent<'v>(
        value: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let recording = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<Recording>())
            .context("evaluate_starlark: recording unavailable")?;
        let mut state = recording.0.borrow_mut();
        let bytes = state.budget.bytes;
        let nodes = state.budget.nodes;
        match state.budget.convert(value, 0) {
            Ok(value) => {
                state.record_bytes += state.budget.bytes - bytes;
                state.record_nodes += state.budget.nodes - nodes;
                state.records.push(value);
                Ok(NoneType)
            }
            Err(error) => {
                state.failed = true;
                Err(error)
            }
        }
    }

    fn recorded_intents<'v>(eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<Value<'v>> {
        let recording = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<Recording>())
            .context("evaluate_starlark: recording unavailable")?;
        let mut state = recording.0.borrow_mut();
        let bytes = state.record_bytes;
        let nodes = state.record_nodes;
        state.budget.nodes = state.budget.nodes.saturating_add(nodes);
        if let Err(error) = state.budget.charge(bytes.saturating_add(8)) {
            state.failed = true;
            return Err(error);
        }
        Ok(json_to_value(
            eval.heap(),
            &Json::Array(state.records.clone()),
        ))
    }
}

struct BoundedError(String);

impl std::fmt::Write for BoundedError {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let available = ERROR_BYTES.saturating_sub(self.0.len());
        if text.len() <= available {
            self.0.push_str(text);
            return Ok(());
        }
        let mut end = available.saturating_sub(3);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.0.push_str(&text[..end]);
        if available >= 3 {
            self.0.push_str("...");
        }
        Err(std::fmt::Error)
    }
}

#[derive(Default)]
struct JsonBudget {
    bytes: usize,
    nodes: usize,
}

impl JsonBudget {
    fn charge(&mut self, bytes: usize) -> Result<()> {
        self.bytes = self.bytes.saturating_add(bytes);
        self.nodes += 1;
        ensure!(
            self.bytes <= JSON_BYTES && self.nodes <= 65_536,
            "evaluate_starlark: JSON size exceeds limit"
        );
        Ok(())
    }

    fn convert(&mut self, value: Value<'_>, depth: usize) -> Result<Json> {
        ensure!(
            depth < 64,
            "evaluate_starlark: JSON nesting exceeds 64 (possibly cyclic value)"
        );
        self.charge(8)?;
        if let Some(text) = value.unpack_str() {
            self.charge(text.len().saturating_mul(6))?;
            return Ok(Json::String(text.to_owned()));
        }
        if value.is_none()
            || value.unpack_bool().is_some()
            || matches!(value.get_type(), "int" | "float")
        {
            let scalar = value
                .to_json_value()
                .map_err(|error| anyhow!("evaluate_starlark: non-JSON scalar: {error}"))?;
            ensure!(
                !scalar.is_null() || value.is_none(),
                "evaluate_starlark: non-JSON number"
            );
            ensure!(
                !scalar
                    .as_number()
                    .is_some_and(|number| number.is_u64() && number.as_i64().is_none()),
                "evaluate_starlark: integer outside signed 64-bit JSON binding range"
            );
            self.charge(scalar.to_string().len())?;
            return Ok(scalar);
        }
        if let Some(list) = ListRef::from_value(value) {
            return list
                .iter()
                .map(|item| self.convert(item, depth + 1))
                .collect::<Result<Vec<_>>>()
                .map(Json::Array);
        }
        if let Some(dict) = DictRef::from_value(value) {
            let mut result = serde_json::Map::new();
            for (key, child) in dict.iter() {
                let key = key
                    .unpack_str()
                    .context("evaluate_starlark: JSON dictionary keys must be strings")?;
                self.charge(key.len().saturating_mul(6).saturating_add(4))?;
                result.insert(key.to_owned(), self.convert(child, depth + 1)?);
            }
            return Ok(Json::Object(result));
        }
        anyhow::bail!(
            "evaluate_starlark: non-JSON value of type `{}`",
            value.get_type()
        )
    }
}
