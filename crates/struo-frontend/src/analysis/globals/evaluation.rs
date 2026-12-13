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
mod api_values;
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
const API_MODULE: &str = "<api>";
const JSON_NODE_BYTES: usize = 16;

/// Per-invocation bounds. Callers may raise the defaults up to fixed ceilings;
/// larger budgets reserve proportionally more of the analysis memory budget.
#[derive(Clone, Copy)]
struct Limits {
    source_bytes: usize,
    modules: usize,
    heap_bytes: usize,
    ticks: u64,
    json_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            source_bytes: SOURCE_BYTES,
            modules: MODULES,
            heap_bytes: HEAP_BYTES,
            ticks: TICKS,
            json_bytes: JSON_BYTES,
        }
    }
}

impl Limits {
    fn parse(value: Option<Value<'_>>) -> Result<Self> {
        let mut limits = Self::default();
        let Some(value) = value else {
            return Ok(limits);
        };
        let dict = DictRef::from_value(value)
            .context("evaluate_starlark: limits must be a dictionary of integers")?;
        for (key, value) in dict.iter() {
            let key = key
                .unpack_str()
                .context("evaluate_starlark: limit names must be strings")?;
            let value = value
                .unpack_i32()
                .and_then(|value| u64::try_from(value).ok())
                .or_else(|| {
                    (value.get_type() == "int")
                        .then(|| value.to_str().parse::<u64>().ok())
                        .flatten()
                })
                .with_context(|| {
                    format!("evaluate_starlark: limit `{key}` must be a non-negative integer")
                })?;
            let bounded = |maximum: u64| -> Result<u64> {
                ensure!(
                    value <= maximum,
                    "evaluate_starlark: limit `{key}` exceeds {maximum}"
                );
                Ok(value)
            };
            match key {
                "source_bytes" => limits.source_bytes = usize::try_from(bounded(64 << 20)?)?,
                "modules" => limits.modules = usize::try_from(bounded(16_384)?)?,
                "heap_bytes" => limits.heap_bytes = usize::try_from(bounded(4 << 30)?)?,
                "ticks" => limits.ticks = bounded(100_000_000_000)?,
                "json_bytes" => limits.json_bytes = usize::try_from(bounded(512 << 20)?)?,
                _ => anyhow::bail!("evaluate_starlark: unknown limit `{key}`"),
            }
        }
        Ok(limits)
    }

    fn reservation(self) -> u64 {
        let requested = self
            .heap_bytes
            .saturating_add(self.json_bytes.saturating_mul(2))
            .saturating_add(self.source_bytes.saturating_mul(2));
        RESERVATION_BYTES.max(u64::try_from(requested).unwrap_or(u64::MAX))
    }
}

#[starlark_module]
pub(super) fn evaluation_globals(builder: &mut GlobalsBuilder) {
    fn starlark_loads<'v>(
        source: &str,
        #[starlark(require = named, default = false)] keyword_only_arguments: bool,
        #[starlark(require = named, default = false)] top_level_statements: bool,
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
        let mut dialect = Dialect::Standard;
        dialect.enable_keyword_only_arguments = keyword_only_arguments;
        dialect.enable_top_level_stmt = top_level_statements;
        let ast = AstModule::parse("<supplied>", source.to_owned(), &dialect)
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
        #[starlark(require = named, default = "")] api: &str,
        #[starlark(require = named)] limits: Option<Value<'v>>,
        #[starlark(require = named, default = false)] keyword_only_arguments: bool,
        #[starlark(require = named, default = false)] top_level_statements: bool,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let limits = Limits::parse(limits)?;
        let resources = with_store(|store| {
            store.map(|store| std::sync::Arc::clone(&store.host_cache.resources))
        })
        .unwrap_or_else(super::super::resources::analysis_resource_pool);
        // Never wait for admission while the enclosing analysis holds resources.
        let reservation = limits.reservation();
        let _permit = resources.try_reserve_memory(reservation).with_context(|| {
            format!(
                "evaluate_starlark: insufficient available analysis memory ({} mebibytes required)",
                reservation >> 20
            )
        })?;
        let mut input_budget = JsonBudget::new(limits.json_bytes);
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
            modules.len() <= limits.modules,
            "evaluate_starlark: module count exceeds {}",
            limits.modules
        );
        let source_limit = limits.source_bytes;
        let mut bytes = source
            .len()
            .checked_add(preamble.len())
            .and_then(|bytes| bytes.checked_add(api.len()))
            .and_then(|bytes| bytes.checked_add(1))
            .context("evaluate_starlark: source size overflow")?;
        ensure!(
            bytes <= source_limit && module_preamble.len() <= source_limit,
            "evaluate_starlark: source bytes exceed {source_limit}"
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
                bytes <= source_limit,
                "evaluate_starlark: source bytes exceed {source_limit}"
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
                mapping.len() <= limits.modules + 1,
                "evaluate_starlark: load_aliases source count exceeds {}",
                limits.modules + 1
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
                let alias_limit = LOAD_ALIASES.max(limits.modules.saturating_mul(64));
                ensure!(
                    count <= alias_limit,
                    "evaluate_starlark: load_aliases count exceeds {alias_limit}"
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
        let base_globals = || {
            let mut globals = GlobalsBuilder::extended_by(&[
                LibraryExtension::StructType,
                LibraryExtension::Json,
                LibraryExtension::SetType,
            ])
            .with(invocation_proxy::globals)
            .with(opaque_lookup::globals)
            .with(opaque_record::globals)
            .with(api_values::globals)
            .with(session_globals);
            if recording {
                globals = globals.with(recording_globals);
            }
            globals
        };
        let mut dialect = Dialect::Standard;
        dialect.enable_keyword_only_arguments = keyword_only_arguments;
        dialect.enable_top_level_stmt = top_level_statements;
        let mut session = Session {
            sources,
            aliases,
            loaded: BTreeMap::new(),
            stack: Vec::new(),
            globals: base_globals().build(),
            dialect,
            ticks: limits.ticks,
            heap: limits.heap_bytes,
            capture_errors,
            recording,
            intents: Recording::new(limits.json_bytes),
        };
        if !api.is_empty() {
            let frozen = session.evaluate_api(api, bindings)?;
            let mut globals = base_globals();
            for name in frozen.names() {
                let name = name.as_str();
                if name.starts_with('_') {
                    continue;
                }
                let value = frozen.get(name)?;
                let value = value
                    .owned_value(globals.frozen_heap())
                    .unpack_frozen()
                    .context("evaluate_starlark: api value is not frozen")?;
                globals.set(name, value);
            }
            session.globals = globals.build();
        }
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
    dialect: Dialect,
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
        let ast = AstModule::parse(name, source.clone(), &self.dialect)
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
        self.intents.0.borrow_mut().modules.push(name.to_owned());
        let output = self.evaluate_module(name, bindings, exports, ast);
        let mut state = self.intents.0.borrow_mut();
        state.modules.pop();
        if let Some(frozen) = self.loaded.get(name) {
            state.loaded.insert(name.to_owned(), frozen.clone());
        }
        drop(state);
        let output = output?;
        self.stack.pop();
        Ok(output)
    }

    /// Evaluates the shared API module once with the root bindings. Its public
    /// bindings become globals of every other module, so values keep one
    /// identity.
    fn evaluate_api(
        &mut self,
        source: &str,
        bindings: &serde_json::Map<String, Json>,
    ) -> Result<FrozenModule> {
        let ast = AstModule::parse(API_MODULE, source.to_owned(), &self.dialect)
            .map_err(|error| anyhow!("evaluate_starlark: parse `{API_MODULE}`: {error}"))?;
        ensure!(
            ast.loads().is_empty(),
            "evaluate_starlark: the api module cannot load other modules"
        );
        self.intents
            .0
            .borrow_mut()
            .modules
            .push(API_MODULE.to_owned());
        let frozen = Module::with_temp_heap(|module| -> Result<_> {
            for (key, value) in bindings {
                module.set(key, json_to_value(module.heap(), value));
            }
            let mut evaluator = Evaluator::new(&module);
            evaluator.extra = Some(&self.intents);
            evaluator.set_max_callstack_size(64)?;
            evaluator.set_max_heap_size(self.heap)?;
            evaluator.set_max_tick_count(self.ticks)?;
            let evaluated = evaluator.eval_module(ast, &self.globals);
            let ticks = evaluator.get_total_tick_count();
            drop(evaluator);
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
            evaluated.map_err(|error| {
                anyhow!("evaluate_starlark: evaluation `{API_MODULE}`: {error}")
            })?;
            let frozen = module
                .freeze()
                .map_err(|error| anyhow!("evaluate_starlark: freeze `{API_MODULE}`: {error:?}"))?;
            let retained = frozen.frozen_heap().allocated_bytes();
            ensure!(
                retained <= self.heap,
                "evaluate_starlark: heap budget exhausted"
            );
            self.ticks -= ticks;
            self.heap -= retained;
            Ok(frozen)
        });
        self.intents.0.borrow_mut().modules.pop();
        frozen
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
            let retained = frozen
                .as_ref()
                .map_or(0, |module| module.frozen_heap().allocated_bytes());
            ensure!(
                retained <= self.heap,
                "evaluate_starlark: heap budget exhausted"
            );
            let output = wrap_module_output(output, capture, error, records);
            Ok((frozen, output, ticks, retained))
        })?;
        self.ticks -= ticks;
        self.heap -= heap;
        if let Some(frozen) = frozen {
            self.loaded.insert(name.to_owned(), frozen);
        }
        Ok(output)
    }
}

fn wrap_module_output(
    output: serde_json::Map<String, Json>,
    capture: bool,
    error: Option<String>,
    records: Option<Vec<Json>>,
) -> Json {
    if !capture && records.is_none() {
        return Json::Object(output);
    }
    let mut envelope = serde_json::Map::new();
    envelope.insert("exports".to_owned(), Json::Object(output));
    if capture {
        envelope.insert("error".to_owned(), error.map_or(Json::Null, Json::String));
    }
    if let Some(records) = records {
        envelope.insert("records".to_owned(), Json::Array(records));
    }
    Json::Object(envelope)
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
    #[derive(starlark::any::ProvidesStaticType)]
    pub(super) struct Recording(pub(super) super::RefCell<super::RecordingState>);
}

impl Recording {
    fn new(json_bytes: usize) -> Self {
        Self(RefCell::new(RecordingState {
            budget: JsonBudget::new(json_bytes),
            records: Vec::new(),
            record_bytes: 0,
            record_nodes: 0,
            failed: false,
            sequence: 0,
            modules: Vec::new(),
            loaded: BTreeMap::new(),
        }))
    }
}

struct RecordingState {
    budget: JsonBudget,
    records: Vec<Json>,
    record_bytes: usize,
    record_nodes: usize,
    failed: bool,
    sequence: u32,
    modules: Vec<String>,
    loaded: BTreeMap<String, FrozenModule>,
}

#[starlark_module]
fn session_globals(builder: &mut GlobalsBuilder) {
    /// A top-level binding of a supplied module this invocation already
    /// evaluated, including underscore-prefixed names, or `None` when the
    /// module does not define it. Unevaluated modules fail.
    fn loaded_symbol<'v>(
        module: &str,
        name: &str,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let recording = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<Recording>())
            .context("loaded_symbol requires an isolated evaluation")?;
        let frozen = recording
            .0
            .borrow()
            .loaded
            .get(module)
            .cloned()
            .with_context(|| format!("loaded_symbol: module `{module}` has not been evaluated"))?;
        Ok(match frozen.get_any_visibility(name) {
            Ok((value, _)) => eval.heap().access_owned_frozen_value(&value),
            Err(_) => Value::new_none(),
        })
    }

    /// The module being evaluated and the source IDs of the active call
    /// frames, outermost first.
    fn evaluation_stack<'v>(eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<Value<'v>> {
        let recording = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<Recording>())
            .context("evaluation_stack requires an isolated evaluation")?;
        let module = recording
            .0
            .borrow()
            .modules
            .last()
            .cloned()
            .unwrap_or_default();
        let frames = eval
            .call_stack()
            .frames
            .into_iter()
            .filter_map(|frame| {
                frame
                    .location
                    .map(|location| location.filename().to_owned())
            })
            .collect::<Vec<_>>();
        Ok(json_to_value(
            eval.heap(),
            &serde_json::json!({"module": module, "frames": frames}),
        ))
    }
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

    fn recorded_intents<'v>(
        #[starlark(require = named)] match_fields: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let recording = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<Recording>())
            .context("evaluate_starlark: recording unavailable")?;
        let filter: Option<Vec<(String, Json)>> = match match_fields {
            None => None,
            Some(v) if v.is_none() => None,
            Some(v) => {
                let dict = starlark::values::dict::DictRef::from_value(v)
                    .context("recorded_intents: match_fields must be a dictionary or None")?;
                let mut pairs = Vec::with_capacity(dict.len());
                for (k, val) in dict.iter() {
                    let key = k
                        .unpack_str()
                        .context("recorded_intents: match_fields keys must be strings")?
                        .to_string();
                    let mut budget = JsonBudget {
                        bytes: 0,
                        nodes: 0,
                        max_bytes: 1 << 20,
                    };
                    let json = budget.convert(val, 0)?;
                    pairs.push((key, json));
                }
                Some(pairs)
            }
        };
        let mut state = recording.0.borrow_mut();
        if let Some(pairs) = filter {
            let mut matched = Vec::new();
            let mut bytes = 8usize;
            for record in &state.records {
                let Some(obj) = record.as_object() else {
                    continue;
                };
                if pairs
                    .iter()
                    .all(|(k, expected)| obj.get(k) == Some(expected))
                {
                    bytes = bytes.saturating_add(record.to_string().len());
                    matched.push(record.clone());
                }
            }
            if let Err(error) = state.budget.charge(bytes) {
                state.failed = true;
                return Err(error);
            }
            return Ok(json_to_value(eval.heap(), &Json::Array(matched)));
        }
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

struct JsonBudget {
    bytes: usize,
    nodes: usize,
    max_bytes: usize,
}

impl Default for JsonBudget {
    fn default() -> Self {
        Self::new(JSON_BYTES)
    }
}

impl JsonBudget {
    fn new(max_bytes: usize) -> Self {
        Self {
            bytes: 0,
            nodes: 0,
            max_bytes,
        }
    }

    fn charge(&mut self, bytes: usize) -> Result<()> {
        self.bytes = self.bytes.saturating_add(bytes);
        self.nodes += 1;
        ensure!(
            self.bytes <= self.max_bytes && self.nodes <= self.max_bytes / JSON_NODE_BYTES,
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
