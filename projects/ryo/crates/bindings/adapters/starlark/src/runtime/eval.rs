//! Starlark prelude compilation, library loading, parameter injection, and entry evaluation.

use crate::constants;
use crate::decode::pack;
use crate::errors;
use crate::runtime::graph;
use crate::types::ParsedLibrary;
use ryo::query::{
    Flag, MatchQueryStage, MultiFilePackSpec, MultiQueryRule, MultiQuerySpec, QueryPackSpec,
    QueryRule, QuerySpec, SdkRuleName,
};
use ryo_bindings::{
    BindingError, BindingLoadRequest, BindingModule, BindingModulePath, BindingMultiLoadRequest,
    BindingParam, BindingParamValue, BindingRuleEntry, BindingSourceText,
};
use starlark::environment::{FrozenModule, Globals, Module};
use starlark::eval::{Evaluator, FileLoader};
use starlark::syntax::AstModule;
use starlark::values::dict::AllocDict;
use starlark::values::list::AllocList;
use starlark::values::{Heap, Value};
use starlark::{Error as StarlarkError, Result as StarlarkResult};
use std::collections::BTreeMap;
use std::io::Error as IoError;

/// Deterministic `FileLoader` resolving `load(...)` statements from pre-frozen library modules.
struct FrozenModuleLoader<'a> {
    /// Frozen library modules indexed by logical module path.
    modules: &'a BTreeMap<BindingModulePath, FrozenModule>,
}

impl FileLoader for FrozenModuleLoader<'_> {
    fn load(&self, path: &str) -> StarlarkResult<FrozenModule> {
        let key = BindingModulePath(Box::from(path));
        match self.modules.get(&key) {
            Some(module) => Ok(module.clone()),
            None => Err(StarlarkError::new_other(IoError::other(path))),
        }
    }
}

impl<'a> FrozenModuleLoader<'a> {
    /// Evaluate `ast` inside `module` with `modules` available for `load(...)` imports.
    fn eval_in_module(
        modules: &'a BTreeMap<BindingModulePath, FrozenModule>,
        module: &Module<'_>,
        ast: AstModule,
        globals: &Globals,
    ) -> Result<(), BindingError> {
        let loader = Self { modules };
        let mut eval = Evaluator::new(module);
        eval.set_loader(&loader);
        match eval.eval_module(ast, globals) {
            Ok(_) => Ok(()),
            Err(err) => Err(errors::evaluation(&err.to_string())),
        }
    }
}

/// Compile and freeze the built-in 5-concept Starlark prelude.
fn compile_prelude(globals: &Globals) -> Result<FrozenModule, BindingError> {
    let path = BindingModulePath(Box::from(constants::PRELUDE_PATH));
    let source = BindingSourceText(Box::from(constants::PRELUDE_SOURCE));
    let ast = graph::parse_ast(&path, &source)?;
    Module::with_temp_heap(|module| -> Result<FrozenModule, BindingError> {
        let eval_result = {
            let mut eval = Evaluator::new(&module);
            eval.eval_module(ast, globals)
        };
        if let Err(err) = eval_result {
            return Err(errors::evaluation(&err.to_string()));
        }
        match module.freeze() {
            Ok(frozen) => Ok(frozen),
            Err(err) => Err(errors::evaluation(&err.err_msg)),
        }
    })
}

/// Explicit slot state holding a parsed library until topological evaluation consumes it.
enum PlannedSlot {
    /// Library has not yet been evaluated.
    Ready(Box<ParsedLibrary>),
    /// Library has already been moved into evaluation.
    Taken,
}

/// Evaluate and freeze every library module in deterministic topological order.
fn evaluate_libraries(
    libraries: &[BindingModule],
    prelude: &FrozenModule,
    globals: &Globals,
) -> Result<BTreeMap<BindingModulePath, FrozenModule>, BindingError> {
    let mut planned = graph::plan_libraries(libraries)?;
    let mut slots: Vec<PlannedSlot> = planned
        .parsed
        .drain(..)
        .map(|lib| PlannedSlot::Ready(Box::new(lib)))
        .collect();
    planned.order.into_iter().try_fold(
        BTreeMap::new(),
        |mut frozen_map, idx| -> Result<BTreeMap<BindingModulePath, FrozenModule>, BindingError> {
            let Some(slot) = slots.get_mut(idx.0) else {
                return Err(errors::evaluation(constants::ERR_LIBRARY_SLOT));
            };
            let ParsedLibrary { path, ast, .. } = match core::mem::replace(slot, PlannedSlot::Taken)
            {
                PlannedSlot::Ready(lib) => *lib,
                PlannedSlot::Taken => {
                    return Err(errors::evaluation(constants::ERR_LIBRARY_SLOT));
                }
            };
            let frozen = Module::with_temp_heap(|module| -> Result<FrozenModule, BindingError> {
                module.import_public_symbols(prelude);
                FrozenModuleLoader::eval_in_module(&frozen_map, &module, ast, globals)?;
                match module.freeze() {
                    Ok(frozen) => Ok(frozen),
                    Err(err) => Err(errors::evaluation(&err.err_msg)),
                }
            })?;
            drop(frozen_map.insert(path, frozen));
            Ok(frozen_map)
        },
    )
}

/// Inject all typed host parameters into `module` under the global `params` dict.
fn inject_params(module: &Module<'_>, params: &[BindingParam]) {
    let heap: Heap<'_> = module.heap();
    let dict = heap.alloc(AllocDict(params.iter().map(|param| {
        let val: Value<'_> = match &param.value {
            BindingParamValue::Text(text) => heap.alloc_str(text.0.as_ref()).to_value(),
            BindingParamValue::Number(num) => heap.alloc(num.0),
            BindingParamValue::Flag(flag) => match flag.0 {
                Flag::Raised => Value::new_bool(true),
                Flag::Lowered => Value::new_bool(false),
            },
            BindingParamValue::TextList(items) => {
                heap.alloc(AllocList(items.iter().map(|item| item.0.as_ref())))
            }
            BindingParamValue::NumberList(items) => {
                heap.alloc(AllocList(items.iter().map(|item| item.0)))
            }
        };
        (param.key.0.as_ref(), val)
    })));
    module.set(constants::PARAMS_GLOBAL, dict);
}

/// Parse one entry AST and verify every `load(...)` path exists in `libraries`.
fn parse_and_check_entry(
    entry: &BindingRuleEntry,
    libraries: &BTreeMap<BindingModulePath, FrozenModule>,
) -> Result<AstModule, BindingError> {
    let ast = graph::parse_ast(&entry.entry_module.path, &entry.entry_module.source)?;
    ast.loads().iter().try_for_each(|load| {
        let key = BindingModulePath(Box::from(load.module_id));
        if libraries.contains_key(&key) {
            Ok(())
        } else {
            Err(errors::unknown_import(load.module_id))
        }
    })?;
    Ok(ast)
}

/// Evaluate one Stage-1 entry module and decode its `QUERY` export.
fn evaluate_stage_one_entry(
    entry: &BindingRuleEntry,
    prelude: &FrozenModule,
    globals: &Globals,
    libraries: &BTreeMap<BindingModulePath, FrozenModule>,
) -> Result<QuerySpec, BindingError> {
    let ast = parse_and_check_entry(entry, libraries)?;
    Module::with_temp_heap(|module| {
        module.import_public_symbols(prelude);
        inject_params(&module, &entry.params);
        FrozenModuleLoader::eval_in_module(libraries, &module, ast, globals)?;
        let Some(exported) = module.get(constants::EXPORT_QUERY) else {
            return Err(errors::invalid_export_context(
                entry.entry_module.path.0.as_ref(),
                constants::ERR_MISSING_QUERY,
            ));
        };
        pack::decode_query_spec(exported)
    })
}

/// Evaluate one 2-stage entry module and decode `MULTI_QUERY` or auto-wrap `QUERY`.
fn evaluate_multi_entry(
    entry: &BindingRuleEntry,
    prelude: &FrozenModule,
    globals: &Globals,
    libraries: &BTreeMap<BindingModulePath, FrozenModule>,
) -> Result<MultiQuerySpec, BindingError> {
    let ast = parse_and_check_entry(entry, libraries)?;
    Module::with_temp_heap(|module| {
        module.import_public_symbols(prelude);
        inject_params(&module, &entry.params);
        FrozenModuleLoader::eval_in_module(libraries, &module, ast, globals)?;
        if let Some(multi_val) = module.get(constants::EXPORT_MULTI_QUERY) {
            pack::decode_multi_query_spec(multi_val)
        } else if let Some(query_val) = module.get(constants::EXPORT_QUERY) {
            let stage_one = pack::decode_query_spec(query_val)?;
            Ok(MultiQuerySpec {
                match_query: MatchQueryStage::Present(stage_one),
                extracts: Vec::new(),
                compares: Vec::new(),
            })
        } else {
            Err(errors::invalid_export_context(
                entry.entry_module.path.0.as_ref(),
                constants::ERR_MISSING_MULTI,
            ))
        }
    })
}

/// Evaluate a validated Stage-1 `BindingLoadRequest` into a typed `QueryPackSpec`.
pub(crate) fn load_stage_one_pack(
    request: BindingLoadRequest,
) -> Result<QueryPackSpec, BindingError> {
    let globals = Globals::standard();
    let prelude = compile_prelude(&globals)?;
    let libraries = evaluate_libraries(&request.libraries, &prelude, &globals)?;
    let pack_rules = request
        .entries
        .iter()
        .map(|entry| {
            let query = evaluate_stage_one_entry(entry, &prelude, &globals, &libraries)?;
            Ok(QueryRule {
                rule_name: SdkRuleName(String::from(entry.rule_name.0.as_str())),
                query,
            })
        })
        .collect::<Result<Vec<QueryRule>, BindingError>>()?;
    Ok(QueryPackSpec {
        pack_rules,
        pack_settings: request.settings,
    })
}

/// Evaluate a validated 2-stage `BindingMultiLoadRequest` into a typed `MultiFilePackSpec`.
pub(crate) fn load_multi_pack(
    request: BindingMultiLoadRequest,
) -> Result<MultiFilePackSpec, BindingError> {
    let globals = Globals::standard();
    let prelude = compile_prelude(&globals)?;
    let libraries = evaluate_libraries(&request.libraries, &prelude, &globals)?;
    let multi_rules = request
        .entries
        .iter()
        .map(|entry| {
            let multi_query = evaluate_multi_entry(entry, &prelude, &globals, &libraries)?;
            Ok(MultiQueryRule {
                multi_rule_name: SdkRuleName(String::from(entry.rule_name.0.as_str())),
                multi_query,
            })
        })
        .collect::<Result<Vec<MultiQueryRule>, BindingError>>()?;
    Ok(MultiFilePackSpec {
        multi_rules,
        hosted_specs: request.hosted_specs,
    })
}
