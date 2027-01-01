//! Guarded Starlark module evaluator, topological library freezer, and recursive param injector.

use super::constants;
use super::types::{
    AttrBudgetCheck, LibraryVisitState, ScalarUnpack, VmActiveLedgerEntry, VmBudgetLookup,
    VmBudgetSlot, VmContainerLen, VmDepth, VmDfsFrame, VmLedgerGuard, VmLedgerRegistry, VmLibIndex,
    VmModuleBudget, VmNativeBytes, VmParamStep, VmParsedLibrary, VmPlannedLibraries,
    VmResolvedBudget, VmTickCount, VmUnpackBuf, VmUnpackStep,
};
use crate::outbound::vm::types::{
    VmArgIdx, VmArgNode, VmAttrName, VmDictEntry, VmEvalOutcome, VmInt, VmSlot, VmText,
};
use core::sync::atomic::Ordering;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{
    ErrorDetail, ParamKey, ParamValue, ScriptEntry, ScriptFile, Source,
};
use ryo_bindings::validation::schema::{MAX_PARAM_DEPTH, MAX_PARAM_NODES};
use starlark::Error as StarlarkError;
use starlark::analysis::AstModuleLint as _;
use starlark::environment::{FrozenModule, Globals, Module};
use starlark::syntax::{AstModule, Dialect};
use starlark::values::dict::{AllocDict, DictRef};
use starlark::values::list::{AllocList, ListRef};
use starlark::values::tuple::TupleRef;
use starlark::values::{Heap, UnpackValue as _, Value};
use std::collections::BTreeMap;
use std::io::Error as IoError;
use std::sync::Arc;
use std::thread::{self, ScopedJoinHandle};

impl Drop for VmLedgerGuard<'_> {
    fn drop(&mut self) {
        let mut active = match self.registry.active.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(pos) = active.iter().rposition(|entry| entry.thread == self.thread) {
            drop(active.remove(pos));
        }
    }
}

/// Bind `budget` as the current thread's active module ledger until the returned RAII guard drops.
pub(super) fn enter_module_budget<'a>(
    registry: &'a VmLedgerRegistry,
    budget: &Arc<VmModuleBudget>,
) -> VmLedgerGuard<'a> {
    let thread = thread::current().id();
    let mut active = match registry.active.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    active.push(VmActiveLedgerEntry {
        thread,
        budget: Arc::clone(budget),
    });
    drop(active);
    VmLedgerGuard { registry, thread }
}

/// Resolve the active evaluating module's unified [`VmModuleBudget`] from `slot`.
pub(super) fn resolve_slot_budget(slot: &VmBudgetSlot) -> VmBudgetLookup {
    match slot {
        VmBudgetSlot::Active { budget, ledger } => VmBudgetLookup::Found(VmResolvedBudget {
            budget: Arc::clone(budget),
            ledger: Arc::clone(ledger),
        }),
        VmBudgetSlot::Ledger(ledger) => {
            let current = thread::current().id();
            let active = match ledger.active.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match active.iter().rev().find(|entry| entry.thread == current) {
                Some(entry) => VmBudgetLookup::Found(VmResolvedBudget {
                    budget: Arc::clone(&entry.budget),
                    ledger: Arc::clone(ledger),
                }),
                None => VmBudgetLookup::Missing,
            }
        }
    }
}

/// Return combined cumulative native bytes + evaluation heap growth for `budget`.
pub(super) fn budget_used_bytes(budget: &VmModuleBudget, heap: Heap<'_>) -> VmNativeBytes {
    let heap_delta = heap
        .allocated_bytes()
        .saturating_sub(budget.baseline_heap.0);
    VmNativeBytes(
        budget
            .native_bytes
            .load(Ordering::Relaxed)
            .saturating_add(heap_delta),
    )
}

/// Return remaining unified native allocation budget for `budget` and `heap` (`0` if exhausted).
pub(super) fn remaining_budget(budget: &VmModuleBudget, heap: Heap<'_>) -> VmNativeBytes {
    VmNativeBytes(
        constants::MAX_NATIVE_ALLOC_BYTES.saturating_sub(budget_used_bytes(budget, heap).0),
    )
}

/// Charge `delta` bytes against `budget` and enforce the unified `MAX_NATIVE_ALLOC_BYTES` ceiling.
pub(super) fn charge_budget(
    budget: &VmModuleBudget,
    delta: VmNativeBytes,
    heap: Heap<'_>,
) -> Result<(), StarlarkError> {
    let prev = budget.native_bytes.fetch_add(delta.0, Ordering::Relaxed);
    let heap_delta = heap
        .allocated_bytes()
        .saturating_sub(budget.baseline_heap.0);
    if prev.saturating_add(delta.0).saturating_add(heap_delta) > constants::MAX_NATIVE_ALLOC_BYTES {
        return Err(StarlarkError::new_other(IoError::other(
            constants::ERR_NATIVE_BUDGET,
        )));
    }
    Ok(())
}

/// Atomically charge `delta` bytes on attribute lookup against the unified module ledger (fail-closed if unbound).
pub(super) fn charge_attr_budget(
    slot: &VmBudgetSlot,
    delta: VmNativeBytes,
    heap: Heap<'_>,
) -> AttrBudgetCheck {
    match resolve_slot_budget(slot) {
        VmBudgetLookup::Found(resolved) => {
            if charge_budget(&resolved.budget, delta, heap).is_err() {
                return AttrBudgetCheck::Exceeded;
            }
            AttrBudgetCheck::Allowed(VmBudgetSlot::Active {
                budget: resolved.budget,
                ledger: resolved.ledger,
            })
        }
        VmBudgetLookup::Missing => AttrBudgetCheck::Exceeded,
    }
}

/// Unpack a primitive Starlark scalar (`None`, `bool`, `str`, `i64`) into `buf.nodes`.
pub(super) fn try_unpack_primitive<'v, H>(
    buf: &mut VmUnpackBuf<'v, H>,
    value: Value<'v>,
) -> Result<ScalarUnpack, StarlarkError> {
    let next_bytes = buf.bytes.0.saturating_add(size_of::<VmArgNode<'v, H>>());
    if next_bytes > buf.max_bytes.0 {
        return Err(StarlarkError::new_other(IoError::other(
            constants::ERR_NATIVE_BUDGET,
        )));
    }
    if value.is_none() {
        buf.bytes = VmNativeBytes(next_bytes);
        let idx = VmArgIdx(buf.nodes.len());
        buf.nodes.push(VmArgNode::None);
        return Ok(ScalarUnpack::Scalar(idx));
    }
    if let Some(flag) = value.unpack_bool() {
        buf.bytes = VmNativeBytes(next_bytes);
        let idx = VmArgIdx(buf.nodes.len());
        buf.nodes.push(if flag {
            VmArgNode::BoolTrue
        } else {
            VmArgNode::BoolFalse
        });
        return Ok(ScalarUnpack::Scalar(idx));
    }
    if let Some(text) = value.unpack_str() {
        let text_bytes = next_bytes.saturating_add(text.len());
        if text_bytes > buf.max_bytes.0 {
            return Err(StarlarkError::new_other(IoError::other(
                constants::ERR_NATIVE_BUDGET,
            )));
        }
        buf.bytes = VmNativeBytes(text_bytes);
        let idx = VmArgIdx(buf.nodes.len());
        buf.nodes.push(VmArgNode::Text(VmText(text)));
        return Ok(ScalarUnpack::Scalar(idx));
    }
    if let Ok(Some(num)) = i64::unpack_value(value) {
        buf.bytes = VmNativeBytes(next_bytes);
        let idx = VmArgIdx(buf.nodes.len());
        buf.nodes.push(VmArgNode::Int(VmInt(num)));
        return Ok(ScalarUnpack::Scalar(idx));
    }
    buf.bytes = VmNativeBytes(next_bytes);
    Ok(ScalarUnpack::Container)
}

/// Verify queued-visit and native-byte headroom (accounting for already-queued siblings) before pushing `len` children.
fn check_container_headroom<'v, H>(
    buf: &VmUnpackBuf<'v, H>,
    len: VmContainerLen,
    remaining: VmContainerLen,
) -> Result<(), StarlarkError> {
    if len.0 > remaining.0 {
        return Err(StarlarkError::new_other(IoError::other(
            constants::ERR_VM_UNPACK_NODES,
        )));
    }
    let step_bytes = size_of::<VmArgNode<'v, H>>().saturating_add(size_of::<VmUnpackStep<'v>>());
    let queued_after = buf.queued_visits.0.saturating_add(len.0);
    if buf
        .bytes
        .0
        .saturating_add(queued_after.saturating_mul(step_bytes))
        > buf.max_bytes.0
    {
        return Err(StarlarkError::new_other(IoError::other(
            constants::ERR_NATIVE_BUDGET,
        )));
    }
    Ok(())
}

/// Push children of a Starlark list, tuple, or dict onto `buf.work` within depth, queued-visit, and byte caps.
pub(super) fn push_container_children<'v, H>(
    buf: &mut VmUnpackBuf<'v, H>,
    value: Value<'v>,
    next_depth: VmDepth,
) -> Result<(), StarlarkError> {
    if next_depth.0 > constants::MAX_UNPACK_DEPTH {
        return Err(StarlarkError::new_other(IoError::other(
            constants::ERR_VM_UNPACK_DEPTH,
        )));
    }
    let in_flight = buf.visited.0.saturating_add(buf.queued_visits.0);
    let remaining = VmContainerLen(constants::MAX_ARG_UNPACK_NODES.saturating_sub(in_flight));
    if let Some(list) = ListRef::from_value(value) {
        let content = list.content();
        check_container_headroom(buf, VmContainerLen(content.len()), remaining)?;
        buf.queued_visits = VmTickCount(buf.queued_visits.0.saturating_add(content.len()));
        buf.work
            .push(VmUnpackStep::BuildList(VmContainerLen(content.len())));
        buf.work.extend(
            content
                .iter()
                .rev()
                .copied()
                .map(|item| VmUnpackStep::Visit(item, next_depth)),
        );
        return Ok(());
    }
    if let Some(tuple) = TupleRef::from_value(value) {
        let content = tuple.content();
        check_container_headroom(buf, VmContainerLen(content.len()), remaining)?;
        buf.queued_visits = VmTickCount(buf.queued_visits.0.saturating_add(content.len()));
        buf.work
            .push(VmUnpackStep::BuildTuple(VmContainerLen(content.len())));
        buf.work.extend(
            content
                .iter()
                .rev()
                .copied()
                .map(|item| VmUnpackStep::Visit(item, next_depth)),
        );
        return Ok(());
    }
    if let Some(dict) = DictRef::from_value(value) {
        let entry_count = dict.len();
        check_container_headroom(buf, VmContainerLen(entry_count), remaining)?;
        let step_bytes =
            size_of::<VmArgNode<'v, H>>().saturating_add(size_of::<VmUnpackStep<'v>>());
        let queued_reserved = buf
            .queued_visits
            .0
            .saturating_add(entry_count)
            .saturating_mul(step_bytes);
        let val_start = buf.dict_vals.len();
        dict.iter().try_for_each(|(raw_key, raw_val)| {
            let Some(key_str) = raw_key.unpack_str() else {
                return Err(StarlarkError::new_other(IoError::other(
                    constants::ERR_DICT_KEY_STR,
                )));
            };
            let key_bytes = buf.bytes.0.saturating_add(key_str.len());
            if key_bytes.saturating_add(queued_reserved) > buf.max_bytes.0 {
                return Err(StarlarkError::new_other(IoError::other(
                    constants::ERR_NATIVE_BUDGET,
                )));
            }
            buf.bytes = VmNativeBytes(key_bytes);
            buf.dict_keys.push(VmText(key_str));
            buf.dict_vals.push(raw_val);
            Ok(())
        })?;
        buf.queued_visits = VmTickCount(buf.queued_visits.0.saturating_add(entry_count));
        buf.work
            .push(VmUnpackStep::BuildDict(VmContainerLen(entry_count)));
        buf.work.extend(
            buf.dict_vals
                .drain(val_start..)
                .rev()
                .map(|val| VmUnpackStep::Visit(val, next_depth)),
        );
        return Ok(());
    }
    Err(StarlarkError::new_other(IoError::other(
        constants::ERR_UNSUPPORTED_ARG_TYPE,
    )))
}

/// Complete a `BuildList`, `BuildTuple`, or `BuildDict` frame on `buf`, failing loudly on stack mismatch.
pub(super) fn finish_container_build<'v, H>(
    buf: &mut VmUnpackBuf<'v, H>,
    step: VmUnpackStep<'v>,
) -> Result<(), StarlarkError> {
    match step {
        VmUnpackStep::BuildList(len) => {
            let Some(split) = buf.out.len().checked_sub(len.0) else {
                return Err(StarlarkError::new_other(IoError::other(
                    constants::ERR_LOWER_STACK,
                )));
            };
            let children = buf.out.split_off(split);
            let idx = VmArgIdx(buf.nodes.len());
            buf.nodes.push(VmArgNode::List(children));
            buf.out.push(idx);
        }
        VmUnpackStep::BuildTuple(len) => {
            let Some(split) = buf.out.len().checked_sub(len.0) else {
                return Err(StarlarkError::new_other(IoError::other(
                    constants::ERR_LOWER_STACK,
                )));
            };
            let children = buf.out.split_off(split);
            let idx = VmArgIdx(buf.nodes.len());
            buf.nodes.push(VmArgNode::Tuple(children));
            buf.out.push(idx);
        }
        VmUnpackStep::BuildDict(len) => {
            let Some(key_split) = buf.dict_keys.len().checked_sub(len.0) else {
                return Err(StarlarkError::new_other(IoError::other(
                    constants::ERR_LOWER_STACK,
                )));
            };
            let Some(val_split) = buf.out.len().checked_sub(len.0) else {
                return Err(StarlarkError::new_other(IoError::other(
                    constants::ERR_LOWER_STACK,
                )));
            };
            let keys = buf.dict_keys.split_off(key_split);
            let vals = buf.out.split_off(val_split);
            if keys.len() != vals.len() {
                return Err(StarlarkError::new_other(IoError::other(
                    constants::ERR_LOWER_STACK,
                )));
            }
            let entries = keys
                .into_iter()
                .zip(vals)
                .map(|(key, entry_val)| VmDictEntry { key, entry_val })
                .collect();
            let idx = VmArgIdx(buf.nodes.len());
            buf.nodes.push(VmArgNode::Dict(entries));
            buf.out.push(idx);
        }
        VmUnpackStep::Visit(..) => {
            return Err(StarlarkError::new_other(IoError::other(
                constants::ERR_LOWER_STACK,
            )));
        }
    }
    Ok(())
}

/// Verify every `load(...)` target declared by `ast` exists in pre-frozen `libraries`.
pub(super) fn check_entry_loads(
    ast: &AstModule,
    libraries: &BTreeMap<ScriptFile, FrozenModule>,
) -> Result<(), BindingError> {
    ast.loads().iter().try_for_each(|load| {
        let key = ScriptFile::from(load.module_id);
        if libraries.contains_key(&key) {
            Ok(())
        } else {
            Err(BindingError::UnknownImport(ErrorDetail(Box::from(
                load.module_id,
            ))))
        }
    })
}

/// Return the canonical Starlark dialect used to parse library and entry modules.
pub(super) const fn starlark_dialect() -> Dialect {
    let mut dialect = Dialect::Standard;
    dialect.enable_top_level_stmt = true;
    dialect
}

/// Wrap a typed evaluation diagnostic into `BindingError::Evaluation`.
pub(super) fn eval_err(msg: VmAttrName<'_>) -> BindingError {
    BindingError::Evaluation(ErrorDetail(Box::from(msg.0)))
}

/// Join a module path and diagnostic reason into `BindingError::InvalidExport` without `format!`.
pub(super) fn invalid_export_err(path: &ScriptFile, detail: VmAttrName<'_>) -> BindingError {
    let mut message = String::with_capacity(
        path.0
            .len()
            .saturating_add(constants::ERR_CTX_SEP.len())
            .saturating_add(detail.0.len()),
    );
    message.push_str(path.0.as_ref());
    message.push_str(constants::ERR_CTX_SEP);
    message.push_str(detail.0);
    BindingError::InvalidExport(ErrorDetail(message.into_boxed_str()))
}

/// Parse, lint (sharing one pre-built known-globals set), and topologically order all library modules.
pub(super) fn plan_libraries(
    libraries: &BTreeMap<ScriptFile, Source>,
    globals_env: &Globals,
) -> Result<VmPlannedLibraries, BindingError> {
    let dialect = starlark_dialect();
    let known = globals_env
        .names()
        .map(|sym| String::from(sym.as_str()))
        .collect();
    let index: BTreeMap<ScriptFile, VmLibIndex> = libraries
        .keys()
        .enumerate()
        .map(|(idx, path)| (ScriptFile::from(path.0.as_ref()), VmLibIndex(idx)))
        .collect();
    let parsed = libraries
        .iter()
        .map(|(path, source)| {
            let ast = match AstModule::parse(
                path.0.as_ref(),
                String::from(source.0.as_ref()),
                &dialect,
            ) {
                Ok(parsed_ast) => parsed_ast,
                Err(err) => return Err(eval_err(VmAttrName(&err.to_string()))),
            };
            let issues = ast.lint(Some(&known));
            if let Some(first) = issues.first() {
                return Err(eval_err(VmAttrName(&first.to_string())));
            }
            let deps = ast
                .loads()
                .iter()
                .map(|load| match index.get(&ScriptFile::from(load.module_id)) {
                    Some(&dep_idx) => Ok(dep_idx),
                    None => Err(BindingError::UnknownImport(ErrorDetail(Box::from(
                        load.module_id,
                    )))),
                })
                .collect::<Result<Vec<VmLibIndex>, BindingError>>()?;
            Ok(VmParsedLibrary {
                path: ScriptFile::from(path.0.as_ref()),
                ast,
                deps,
            })
        })
        .collect::<Result<Vec<VmParsedLibrary>, BindingError>>()?;
    let count = parsed.len();
    let mut state = vec![LibraryVisitState::Unvisited; count];
    let mut order = Vec::with_capacity(count);
    let mut work = Vec::with_capacity(count.saturating_mul(2_usize));
    work.extend(
        (0_usize..count)
            .rev()
            .map(|idx| VmDfsFrame::Enter(VmLibIndex(idx))),
    );
    while let Some(frame) = work.pop() {
        match frame {
            VmDfsFrame::Enter(idx) => {
                let Some(current) = state.get(idx.0).copied() else {
                    return Err(eval_err(VmAttrName(constants::ERR_LIBRARY_INDEX)));
                };
                match current {
                    LibraryVisitState::Visited => {}
                    LibraryVisitState::Visiting => return Err(BindingError::CyclicImport),
                    LibraryVisitState::Unvisited => {
                        if let Some(slot) = state.get_mut(idx.0) {
                            *slot = LibraryVisitState::Visiting;
                        }
                        work.push(VmDfsFrame::Exit(idx));
                        if let Some(lib) = parsed.get(idx.0) {
                            work.extend(lib.deps.iter().rev().copied().map(VmDfsFrame::Enter));
                        }
                    }
                }
            }
            VmDfsFrame::Exit(idx) => {
                if let Some(slot) = state.get_mut(idx.0)
                    && *slot == LibraryVisitState::Visiting
                {
                    *slot = LibraryVisitState::Visited;
                    order.push(idx);
                }
            }
        }
    }
    Ok(VmPlannedLibraries { parsed, order })
}

/// Inject all typed recursive host parameters into a fresh entry `module` via one flat worklist.
pub(super) fn inject_params(module: &Module<'_>, entry: &ScriptEntry) -> Result<(), BindingError> {
    let heap = module.heap();
    let top_keys: Vec<&ParamKey> = entry.params.keys().collect();
    let mut visited = VmTickCount(0_usize);
    let mut work: Vec<VmParamStep<'_>> =
        Vec::with_capacity(entry.params.len().saturating_add(1_usize));
    let mut out: Vec<Value<'_>> = Vec::with_capacity(entry.params.len().saturating_add(1_usize));
    work.push(VmParamStep::BuildMap(top_keys));
    work.extend(
        entry
            .params
            .values()
            .rev()
            .map(|val| VmParamStep::Visit(val, VmDepth(0_usize))),
    );
    while let Some(step) = work.pop() {
        match step {
            VmParamStep::Visit(node, depth) => {
                if depth.0 > MAX_PARAM_DEPTH {
                    return Err(BindingError::ParamBudgetExceeded);
                }
                visited = VmTickCount(visited.0.saturating_add(1_usize));
                if visited.0 > MAX_PARAM_NODES {
                    return Err(BindingError::ParamBudgetExceeded);
                }
                match node {
                    ParamValue::Text(text) => {
                        out.push(heap.alloc_str(text.0.as_ref()).to_value());
                    }
                    ParamValue::Number(num) => out.push(heap.alloc(num.0)),
                    ParamValue::True => out.push(Value::new_bool(true)),
                    ParamValue::False => out.push(Value::new_bool(false)),
                    ParamValue::List(items) => {
                        if items.len() > MAX_PARAM_NODES.saturating_sub(visited.0) {
                            return Err(BindingError::ParamBudgetExceeded);
                        }
                        let next_depth = VmDepth(depth.0.saturating_add(1_usize));
                        work.push(VmParamStep::BuildList(VmContainerLen(items.len())));
                        work.extend(
                            items
                                .iter()
                                .rev()
                                .map(|item| VmParamStep::Visit(item, next_depth)),
                        );
                    }
                    ParamValue::Map(entries) => {
                        if entries.len() > MAX_PARAM_NODES.saturating_sub(visited.0) {
                            return Err(BindingError::ParamBudgetExceeded);
                        }
                        let next_depth = VmDepth(depth.0.saturating_add(1_usize));
                        let keys: Vec<&ParamKey> = entries.keys().collect();
                        work.push(VmParamStep::BuildMap(keys));
                        work.extend(
                            entries
                                .values()
                                .rev()
                                .map(|val| VmParamStep::Visit(val, next_depth)),
                        );
                    }
                }
            }
            VmParamStep::BuildList(count) => {
                let Some(split) = out.len().checked_sub(count.0) else {
                    return Err(eval_err(VmAttrName(constants::ERR_LOWER_STACK)));
                };
                let children = out.split_off(split);
                out.push(heap.alloc(AllocList(children)));
            }
            VmParamStep::BuildMap(keys) => {
                let Some(split) = out.len().checked_sub(keys.len()) else {
                    return Err(eval_err(VmAttrName(constants::ERR_LOWER_STACK)));
                };
                let vals = out.split_off(split);
                if keys.len() != vals.len() {
                    return Err(eval_err(VmAttrName(constants::ERR_LOWER_STACK)));
                }
                out.push(heap.alloc(AllocDict(
                    keys.into_iter().map(|key| key.0.as_ref()).zip(vals),
                )));
            }
        }
    }
    let Some(params_dict) = out.pop() else {
        return Err(eval_err(VmAttrName(constants::ERR_LOWER_STACK)));
    };
    module.set(constants::PARAMS_GLOBAL, params_dict);
    Ok(())
}

/// Join scoped worker handles into a flat outcome list, surfacing worker panics cleanly.
pub(super) fn collect_worker_handles(
    handles: Vec<ScopedJoinHandle<'_, Vec<VmEvalOutcome>>>,
) -> Vec<VmEvalOutcome> {
    handles
        .into_iter()
        .flat_map(|handle| match handle.join() {
            Ok(chunk) => chunk,
            Err(panic_payload) => {
                drop(panic_payload);
                vec![VmEvalOutcome {
                    slot: VmSlot(0_usize),
                    outcome: Err(eval_err(VmAttrName(constants::ERR_WORKER_PANIC))),
                }]
            }
        })
        .collect()
}
