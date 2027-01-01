//! Measured Starlark-Rust VM adapter unifying `VmOutboundPort` and Starlark host value dispatch.

use super::connection;
use super::constants;
use super::types::{
    AttrBudgetCheck, ExtractQueryFn, ScalarUnpack, VmAdapterState, VmBinaryArithResult,
    VmBudgetLookup, VmBudgetSlot, VmDepth, VmDispatch, VmEvalContext, VmLedgerRegistry,
    VmModuleBudget, VmModuleTag, VmNativeBytes, VmParsedLibrary, VmPlannedSlot, VmRuntimeState,
    VmTickCount, VmUnpackBuf, VmUnpackStep, VmUnpackedCall,
};
use crate::outbound::vm::interface::VmOutboundPort;
use crate::outbound::vm::types::{
    VmArgIdx, VmArgNode, VmArithOp, VmArithOutcome, VmAttrLookup, VmAttrName, VmBatchOutcomes,
    VmBatchRequest, VmByteEstimate, VmCallInput, VmEvalOutcome, VmGlobalEntry, VmNamedArg, VmSlot,
    VmText, VmVarNeed,
};
use allocative::Allocative;
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use core::sync::atomic::{AtomicUsize, Ordering};
use instrumentation::{Instruments, PointName};
use ryo::query::select::{NodeVar, Query};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{ScriptEntry, ScriptFile, Source};
use starlark::analysis::AstModuleLint as _;
use starlark::environment::{FrozenModule, GlobalsBuilder, Module};
use starlark::eval::{Arguments, Evaluator, ReturnFileLoader};
use starlark::syntax::AstModule;
use starlark::values::{
    AllocFrozenValue, AllocValue, FreezeResult, Freezer, FrozenHeap, FrozenValue, Heap,
    NoSerialize as StarlarkOpaque, StarlarkValue, Value, ValueLike as _, starlark_value,
};
use starlark::{Error as StarlarkError, Result as StarlarkResult};
use std::collections::BTreeMap;
use std::io::Error as IoError;
use std::sync::{Arc, Mutex};

/// Measured Starlark-Rust implementation of [`VmOutboundPort`] and native Starlark host values.
#[derive(Debug, starlark::any::ProvidesStaticType, StarlarkOpaque, Allocative)]
#[allocative(bound = "")]
pub(super) struct VmStarlarkRustAdapter<H: 'static, I: 'static> {
    /// Active runtime coordinator state or bound Starlark heap value state.
    #[allocative(skip)]
    state: VmAdapterState<H, I>,
}

impl<H, I> PartialEq for VmStarlarkRustAdapter<H, I>
where
    H: PartialEq + 'static,
    I: 'static,
{
    fn eq(&self, other: &Self) -> bool {
        match (&self.state, &other.state) {
            (
                VmAdapterState::Value { handle: lhs, .. },
                VmAdapterState::Value { handle: rhs, .. },
            ) => lhs == rhs,
            (VmAdapterState::Runtime(_), VmAdapterState::Runtime(_)) => true,
            (VmAdapterState::Runtime(_), VmAdapterState::Value { .. })
            | (VmAdapterState::Value { .. }, VmAdapterState::Runtime(_)) => false,
        }
    }
}

impl<H, I> Eq for VmStarlarkRustAdapter<H, I>
where
    H: Eq + 'static,
    I: 'static,
{
}

impl<H, I> Display for VmStarlarkRustAdapter<H, I>
where
    H: 'static,
    I: 'static,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match &self.state {
            VmAdapterState::Value { handle, ops, .. } => {
                f.write_str((ops.handle_meta)(handle).display_label.0)
            }
            VmAdapterState::Runtime(_) => f.write_str(constants::DISP_ROOT_SERVICE),
        }
    }
}

impl<'v, H, I> AllocValue<'v> for VmStarlarkRustAdapter<H, I>
where
    H: Clone + Debug + PartialEq + Eq + Send + Sync + 'static,
    I: Instruments + Debug + Send + Sync + 'static,
{
    fn alloc_value(self, heap: Heap<'v>) -> Value<'v> {
        heap.alloc_simple(self)
    }
}

impl<H, I> AllocFrozenValue for VmStarlarkRustAdapter<H, I>
where
    H: Clone + Debug + PartialEq + Eq + Send + Sync + 'static,
    I: Instruments + Debug + Send + Sync + 'static,
{
    fn alloc_frozen_value(self, heap: &FrozenHeap) -> FrozenValue {
        heap.alloc_simple(self)
    }
}

impl<H, I> VmStarlarkRustAdapter<H, I>
where
    H: Clone + Debug + PartialEq + Eq + Send + Sync + 'static,
    I: Instruments + Debug + Send + Sync + 'static,
{
    /// Build immutable Starlark `Globals` once and bind the runtime coordinator and instruments.
    pub(super) fn new(
        entries: Vec<VmGlobalEntry<H>>,
        ops: VmDispatch<H, I>,
        extract_query: ExtractQueryFn<H>,
        instruments: I,
    ) -> Self {
        let ledger = Arc::new(VmLedgerRegistry {
            active: Mutex::new(Vec::new()),
        });
        let mut builder = GlobalsBuilder::standard();
        for entry in entries {
            builder.set(
                entry.name.0,
                Self {
                    state: VmAdapterState::Value {
                        handle: entry.handle,
                        ops,
                        budget: VmBudgetSlot::Ledger(Arc::clone(&ledger)),
                    },
                },
            );
        }
        let globals = builder.build();
        Self {
            state: VmAdapterState::Runtime(Box::new(VmRuntimeState {
                globals,
                extract_query,
                instruments: Arc::new(instruments),
                ledger,
            })),
        }
    }

    /// Iteratively unpack `root` into `buf` with zero-copy strings, lazy container stacks, and caps.
    fn unpack_one<'v>(
        buf: &mut VmUnpackBuf<'v, H>,
        root: Value<'v>,
    ) -> Result<VmArgIdx, StarlarkError> {
        if buf.visited.0 >= constants::MAX_ARG_UNPACK_NODES {
            return Err(StarlarkError::new_other(IoError::other(
                constants::ERR_VM_UNPACK_NODES,
            )));
        }
        buf.visited = VmTickCount(buf.visited.0.saturating_add(1_usize));
        if let ScalarUnpack::Scalar(idx) = connection::try_unpack_primitive(buf, root)? {
            return Ok(idx);
        }
        if let Some(bound) = root.downcast_ref::<Self>() {
            let VmAdapterState::Value { handle, .. } = &bound.state else {
                return Err(StarlarkError::new_other(IoError::other(
                    constants::ERR_UNSUPPORTED_ARG_TYPE,
                )));
            };
            let idx = VmArgIdx(buf.nodes.len());
            buf.nodes.push(VmArgNode::Handle(handle));
            return Ok(idx);
        }
        buf.work.clear();
        buf.work.shrink_to(64_usize);
        buf.queued_visits = VmTickCount(0_usize);
        buf.out.clear();
        buf.out.shrink_to(64_usize);
        buf.dict_keys.clear();
        buf.dict_keys.shrink_to(64_usize);
        buf.dict_vals.clear();
        buf.dict_vals.shrink_to(64_usize);
        connection::push_container_children(buf, root, VmDepth(1_usize))?;
        while let Some(step) = buf.work.pop() {
            match step {
                VmUnpackStep::Visit(value, depth) => {
                    buf.queued_visits = VmTickCount(buf.queued_visits.0.saturating_sub(1_usize));
                    if depth.0 > constants::MAX_UNPACK_DEPTH {
                        return Err(StarlarkError::new_other(IoError::other(
                            constants::ERR_VM_UNPACK_DEPTH,
                        )));
                    }
                    if buf.visited.0 >= constants::MAX_ARG_UNPACK_NODES {
                        return Err(StarlarkError::new_other(IoError::other(
                            constants::ERR_VM_UNPACK_NODES,
                        )));
                    }
                    buf.visited = VmTickCount(buf.visited.0.saturating_add(1_usize));
                    if let ScalarUnpack::Scalar(idx) = connection::try_unpack_primitive(buf, value)?
                    {
                        buf.out.push(idx);
                    } else if let Some(bound) = value.downcast_ref::<Self>() {
                        let VmAdapterState::Value { handle, .. } = &bound.state else {
                            return Err(StarlarkError::new_other(IoError::other(
                                constants::ERR_UNSUPPORTED_ARG_TYPE,
                            )));
                        };
                        let idx = VmArgIdx(buf.nodes.len());
                        buf.nodes.push(VmArgNode::Handle(handle));
                        buf.out.push(idx);
                    } else {
                        connection::push_container_children(
                            buf,
                            value,
                            VmDepth(depth.0.saturating_add(1_usize)),
                        )?;
                    }
                }
                build @ (VmUnpackStep::BuildList(_)
                | VmUnpackStep::BuildTuple(_)
                | VmUnpackStep::BuildDict(_)) => {
                    connection::finish_container_build(buf, build)?;
                }
            }
        }
        match buf.out.pop() {
            Some(idx) => Ok(idx),
            None => Err(StarlarkError::new_other(IoError::other(
                constants::ERR_LOWER_STACK,
            ))),
        }
    }

    /// Unpack Starlark `Arguments` into a flat zero-copy `VmCallInput` within `max_bytes`.
    fn unpack_arguments<'v>(
        args_in: &Arguments<'v, '_>,
        heap: Heap<'v>,
        max_bytes: VmNativeBytes,
    ) -> Result<VmUnpackedCall<'v, H>, StarlarkError> {
        let arg_count = args_in.len()?;
        if arg_count > constants::MAX_ARG_UNPACK_NODES {
            return Err(StarlarkError::new_other(IoError::other(
                constants::ERR_VM_UNPACK_NODES,
            )));
        }
        if arg_count.saturating_mul(size_of::<VmArgNode<'v, H>>()) > max_bytes.0 {
            return Err(StarlarkError::new_other(IoError::other(
                constants::ERR_NATIVE_BUDGET,
            )));
        }
        let mut buf = VmUnpackBuf {
            nodes: Vec::with_capacity(arg_count),
            work: Vec::new(),
            out: Vec::new(),
            dict_keys: Vec::new(),
            dict_vals: Vec::new(),
            visited: VmTickCount(0_usize),
            queued_visits: VmTickCount(0_usize),
            bytes: VmNativeBytes(0_usize),
            max_bytes,
        };
        let positional = args_in
            .positions(heap)?
            .map(|raw_pos| Self::unpack_one(&mut buf, raw_pos))
            .collect::<Result<Vec<VmArgIdx>, StarlarkError>>()?;
        let kw_map = args_in.names_map()?;
        let keywords = kw_map
            .into_iter()
            .map(|(raw_key, raw_val)| {
                let key_str = raw_key.as_str();
                let next_bytes = buf.bytes.0.saturating_add(key_str.len());
                if next_bytes > buf.max_bytes.0 {
                    return Err(StarlarkError::new_other(IoError::other(
                        constants::ERR_NATIVE_BUDGET,
                    )));
                }
                buf.bytes = VmNativeBytes(next_bytes);
                let arg = Self::unpack_one(&mut buf, raw_val)?;
                Ok(VmNamedArg {
                    key: VmText(key_str),
                    arg,
                })
            })
            .collect::<Result<Vec<VmNamedArg<'v>>, StarlarkError>>()?;
        Ok(VmUnpackedCall {
            input: VmCallInput {
                arena: buf.nodes,
                positional,
                keywords,
            },
            bytes: buf.bytes,
        })
    }

    /// Execute one binary arithmetic operation (`add`, `radd`, `sub`) against the unified module ledger.
    fn eval_binary_arith<'v>(
        &self,
        op: VmArithOp,
        operand: Value<'v>,
        heap: Heap<'v>,
    ) -> VmBinaryArithResult<'v> {
        let VmAdapterState::Value {
            handle,
            ops,
            budget,
        } = &self.state
        else {
            return VmBinaryArithResult::NotScalar;
        };
        let resolved = match connection::resolve_slot_budget(budget) {
            VmBudgetLookup::Found(found) => found,
            VmBudgetLookup::Missing => {
                return VmBinaryArithResult::Applied(Err(StarlarkError::new_other(
                    IoError::other(constants::ERR_MISSING_EVAL_CTX),
                )));
            }
        };
        let remaining = connection::remaining_budget(&resolved.budget, heap);
        let mut buf = VmUnpackBuf {
            nodes: Vec::with_capacity(1_usize),
            work: Vec::new(),
            out: Vec::new(),
            dict_keys: Vec::new(),
            dict_vals: Vec::new(),
            visited: VmTickCount(0_usize),
            queued_visits: VmTickCount(0_usize),
            bytes: VmNativeBytes(0_usize),
            max_bytes: remaining,
        };
        let idx = match Self::unpack_one(&mut buf, operand) {
            Ok(val) => val,
            Err(err) => return VmBinaryArithResult::Applied(Err(err)),
        };
        let input = VmCallInput {
            arena: buf.nodes,
            positional: vec![idx],
            keywords: Vec::new(),
        };
        if let Err(err) = connection::charge_budget(&resolved.budget, buf.bytes, heap) {
            return VmBinaryArithResult::Applied(Err(err));
        }
        let arith_cap = connection::remaining_budget(&resolved.budget, heap);
        match (ops.eval_arith.0)(op, handle, &input, VmByteEstimate(arith_cap.0)) {
            Ok(VmArithOutcome::Applied(next)) => {
                let est = (ops.handle_meta)(&next).bytes;
                if let Err(err) =
                    connection::charge_budget(&resolved.budget, VmNativeBytes(est.0), heap)
                {
                    return VmBinaryArithResult::Applied(Err(err));
                }
                VmBinaryArithResult::Applied(Ok(heap.alloc(Self {
                    state: VmAdapterState::Value {
                        handle: next,
                        ops: *ops,
                        budget: VmBudgetSlot::Active {
                            budget: resolved.budget,
                            ledger: resolved.ledger,
                        },
                    },
                })))
            }
            Ok(VmArithOutcome::NotScalar) => VmBinaryArithResult::NotScalar,
            Err(err) => VmBinaryArithResult::Applied(Err(StarlarkError::new_other(
                IoError::other(err.0.as_ref()),
            ))),
        }
    }

    /// Extract the top-level exported `QUERY` from an evaluated entry `module`.
    fn extract_exported_query(
        &self,
        entry: &ScriptEntry,
        module: &Module<'_>,
    ) -> Result<Arc<Query>, BindingError> {
        let VmAdapterState::Runtime(runtime) = &self.state else {
            return Err(connection::eval_err(VmAttrName(
                constants::ERR_MISSING_EVAL_CTX,
            )));
        };
        let Some(exported) = module.get(constants::EXPORT_QUERY) else {
            return Err(connection::invalid_export_err(
                &entry.path,
                VmAttrName(constants::ERR_MISSING_QUERY),
            ));
        };
        let Some(bound) = exported.downcast_ref::<Self>() else {
            return Err(connection::invalid_export_err(
                &entry.path,
                VmAttrName(constants::ERR_VM_EXPORT_NOT_QUERY),
            ));
        };
        let VmAdapterState::Value { handle, .. } = &bound.state else {
            return Err(connection::invalid_export_err(
                &entry.path,
                VmAttrName(constants::ERR_VM_EXPORT_NOT_QUERY),
            ));
        };
        (runtime.extract_query.0)(handle)
            .map_err(|err| connection::invalid_export_err(&entry.path, VmAttrName(err.0.as_ref())))
    }

    /// Evaluate `ast` inside a fresh `module` with bound ledger, instruments, and exact VM caps.
    fn eval_guarded_module(
        &self,
        modules: &BTreeMap<ScriptFile, FrozenModule>,
        module: &Module<'_>,
        ast: AstModule,
        module_tag: VmModuleTag,
    ) -> Result<(), BindingError> {
        let VmAdapterState::Runtime(runtime) = &self.state else {
            return Err(connection::eval_err(VmAttrName(
                constants::ERR_MISSING_EVAL_CTX,
            )));
        };
        let budget = Arc::new(VmModuleBudget {
            native_bytes: AtomicUsize::new(0_usize),
            baseline_heap: VmNativeBytes(module.heap().allocated_bytes()),
        });
        let ledger_guard = connection::enter_module_budget(runtime.ledger.as_ref(), &budget);
        let loader_map = modules
            .iter()
            .map(|(path, frozen)| (path.0.as_ref(), frozen))
            .collect();
        let loader = ReturnFileLoader {
            modules: &loader_map,
        };
        let ctx = VmEvalContext {
            module_tag,
            next_seq: AtomicUsize::new(1_usize),
            budget: Arc::clone(&budget),
            ledger: Arc::clone(&runtime.ledger),
            instruments: Arc::clone(&runtime.instruments),
        };
        let mut eval = Evaluator::new(module);
        eval.disable_gc();
        eval.set_loader(&loader);
        eval.extra = Some(&ctx);
        let cap_res = eval
            .set_max_callstack_size(constants::MAX_EVAL_CALLSTACK)
            .and_then(|()| eval.set_max_heap_size(constants::MAX_EVAL_HEAP_BYTES))
            .and_then(|()| eval.set_max_tick_count(constants::MAX_EVAL_TICKS));
        let outcome = if let Err(err) = cap_res {
            Err(connection::eval_err(VmAttrName(&err.to_string())))
        } else {
            let eval_res = eval.eval_module(ast, &runtime.globals);
            if connection::budget_used_bytes(&budget, eval.heap()).0
                > constants::MAX_NATIVE_ALLOC_BYTES
            {
                Err(connection::eval_err(VmAttrName(
                    constants::ERR_NATIVE_BUDGET,
                )))
            } else if let Err(err) = eval_res {
                Err(connection::eval_err(VmAttrName(&err.to_string())))
            } else if eval
                .heap()
                .allocated_bytes()
                .saturating_add(eval.frozen_heap().allocated_bytes())
                > constants::MAX_EVAL_HEAP_BYTES
            {
                Err(connection::eval_err(VmAttrName(constants::ERR_EVAL_HEAP)))
            } else {
                Ok(())
            }
        };
        drop(ledger_guard);
        outcome
    }

    /// Evaluate and freeze every library module once in deterministic topological order.
    fn evaluate_libraries(
        &self,
        libraries: &BTreeMap<ScriptFile, Source>,
    ) -> Result<BTreeMap<ScriptFile, FrozenModule>, BindingError> {
        let VmAdapterState::Runtime(runtime) = &self.state else {
            return Err(connection::eval_err(VmAttrName(
                constants::ERR_MISSING_EVAL_CTX,
            )));
        };
        let mut planned = connection::plan_libraries(libraries, &runtime.globals)?;
        let mut slots: Vec<VmPlannedSlot> = planned
            .parsed
            .drain(..)
            .map(|lib| VmPlannedSlot::Ready(Box::new(lib)))
            .collect();
        planned.order.into_iter().enumerate().try_fold(
            BTreeMap::new(),
            |mut frozen_map,
             (topo_ord, idx)|
             -> Result<BTreeMap<ScriptFile, FrozenModule>, BindingError> {
                let Some(slot) = slots.get_mut(idx.0) else {
                    return Err(connection::eval_err(VmAttrName(
                        constants::ERR_LIBRARY_SLOT,
                    )));
                };
                let VmParsedLibrary { path, ast, .. } =
                    match core::mem::replace(slot, VmPlannedSlot::Taken) {
                        VmPlannedSlot::Ready(lib) => *lib,
                        VmPlannedSlot::Taken => {
                            return Err(connection::eval_err(VmAttrName(
                                constants::ERR_LIBRARY_SLOT,
                            )));
                        }
                    };
                let module_tag = VmModuleTag(topo_ord.saturating_add(1_usize));
                let frozen =
                    Module::with_temp_heap(|module| -> Result<FrozenModule, BindingError> {
                        self.eval_guarded_module(&frozen_map, &module, ast, module_tag)?;
                        match module.freeze() {
                            Ok(frozen) => Ok(frozen),
                            Err(err) => Err(connection::eval_err(VmAttrName(&err.err_msg))),
                        }
                    })?;
                drop(frozen_map.insert(path, frozen));
                Ok(frozen_map)
            },
        )
    }

    /// Check loads, evaluate, and extract one parsed entry AST in a fresh isolated `Module`.
    fn evaluate_entry_ast(
        &self,
        entry: &ScriptEntry,
        ast: AstModule,
        libs_ref: &BTreeMap<ScriptFile, FrozenModule>,
    ) -> Result<Query, BindingError> {
        let VmAdapterState::Runtime(runtime) = &self.state else {
            return Err(connection::eval_err(VmAttrName(
                constants::ERR_MISSING_EVAL_CTX,
            )));
        };
        connection::check_entry_loads(&ast, libs_ref)?;
        let (extracted, drop_start) = Module::with_temp_heap(|module| {
            let eval_out = connection::inject_params(&module, entry)
                .and_then(|()| {
                    self.eval_guarded_module(libs_ref, &module, ast, VmModuleTag(0_usize))
                })
                .and_then(|()| self.extract_exported_query(entry, &module));
            let start = runtime.instruments.enter(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(VmStarlarkRustAdapter.drop_module)
            )));
            (eval_out, start)
        });
        runtime.instruments.leave(drop_start, &[]);
        let query_arc = extracted?;
        match Arc::try_unwrap(query_arc) {
            Ok(owned) => Ok(owned),
            Err(shared) => Ok((*shared).clone()),
        }
    }
}

#[starlark_value(type = "ryo.value")]
impl<'v, H, I> StarlarkValue<'v> for VmStarlarkRustAdapter<H, I>
where
    H: Clone + Debug + PartialEq + Eq + Send + Sync + 'static,
    I: Instruments + Debug + Send + Sync + 'static,
{
    type Canonical = Self;

    fn try_freeze_directly(&self, freezer: &Freezer<'_>) -> Option<FreezeResult<FrozenValue>> {
        let VmAdapterState::Value {
            handle,
            ops,
            budget,
        } = &self.state
        else {
            return None;
        };
        let frozen_slot = match budget {
            VmBudgetSlot::Active { ledger, .. } | VmBudgetSlot::Ledger(ledger) => {
                VmBudgetSlot::Ledger(Arc::clone(ledger))
            }
        };
        Some(Ok(freezer.alloc(Self {
            state: VmAdapterState::Value {
                handle: handle.clone(),
                ops: *ops,
                budget: frozen_slot,
            },
        })))
    }

    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        let VmAdapterState::Value {
            handle,
            ops,
            budget,
        } = &self.state
        else {
            return None;
        };
        match (ops.resolve_attr)(handle, VmAttrName(attribute)) {
            VmAttrLookup::Found(next) => {
                let est = (ops.handle_meta)(&next).bytes;
                let AttrBudgetCheck::Allowed(next_slot) =
                    connection::charge_attr_budget(budget, VmNativeBytes(est.0), heap)
                else {
                    return None;
                };
                Some(heap.alloc(Self {
                    state: VmAdapterState::Value {
                        handle: next,
                        ops: *ops,
                        budget: next_slot,
                    },
                }))
            }
            VmAttrLookup::Missing => None,
        }
    }

    fn has_attr(&self, attribute: &str, heap: Heap<'v>) -> bool {
        if heap.allocated_bytes() > constants::MAX_EVAL_HEAP_BYTES {
            return false;
        }
        let VmAdapterState::Value { handle, ops, .. } = &self.state else {
            return false;
        };
        matches!(
            (ops.resolve_attr)(handle, VmAttrName(attribute)),
            VmAttrLookup::Found(_)
        )
    }

    fn invoke(
        &self,
        me: Value<'v>,
        args_in: &Arguments<'v, '_>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> StarlarkResult<Value<'v>> {
        let receiver = match me.downcast_ref::<Self>() {
            Some(bound) => bound,
            None => self,
        };
        let VmAdapterState::Value { handle, ops, .. } = &receiver.state else {
            return Err(StarlarkError::new_other(IoError::other(
                constants::ERR_UNSUPPORTED_ARG_TYPE,
            )));
        };
        let Some(extra) = eval.extra else {
            return Err(StarlarkError::new_other(IoError::other(
                constants::ERR_MISSING_EVAL_CTX,
            )));
        };
        let Some(ctx) = extra.downcast_ref::<VmEvalContext<I>>() else {
            return Err(StarlarkError::new_other(IoError::other(
                constants::ERR_MISSING_EVAL_CTX,
            )));
        };
        let new_var = match (ops.handle_meta)(handle).var_need {
            VmVarNeed::Zero => NodeVar::root(),
            VmVarNeed::One => {
                let current = ctx.next_seq.load(Ordering::Relaxed);
                let Some(next) = current.checked_add(1_usize) else {
                    return Err(StarlarkError::new_other(IoError::other(
                        constants::ERR_VAR_OVERFLOW,
                    )));
                };
                ctx.next_seq.store(next, Ordering::Relaxed);
                NodeVar::scoped(ctx.module_tag.0.into(), current.into())
            }
        };
        let active_budget = VmBudgetSlot::Active {
            budget: Arc::clone(&ctx.budget),
            ledger: Arc::clone(&ctx.ledger),
        };
        let remaining = connection::remaining_budget(&ctx.budget, eval.heap());
        let unpacked = Self::unpack_arguments(args_in, eval.heap(), remaining)?;
        connection::charge_budget(&ctx.budget, unpacked.bytes, eval.heap())?;
        let invoke_cap = connection::remaining_budget(&ctx.budget, eval.heap());
        let result = (ops.invoke)(
            handle,
            &unpacked.input,
            new_var,
            VmByteEstimate(invoke_cap.0),
            ctx.instruments.as_ref(),
        )
        .map_err(|err| StarlarkError::new_other(IoError::other(err.0.as_ref())))?;
        let est = (ops.handle_meta)(&result).bytes;
        connection::charge_budget(&ctx.budget, VmNativeBytes(est.0), eval.heap())?;
        Ok(eval.heap().alloc(Self {
            state: VmAdapterState::Value {
                handle: result,
                ops: *ops,
                budget: active_budget,
            },
        }))
    }

    fn add(&self, rhs: Value<'v>, heap: Heap<'v>) -> Option<StarlarkResult<Value<'v>>> {
        match self.eval_binary_arith(VmArithOp::Add, rhs, heap) {
            VmBinaryArithResult::Applied(result) => Some(result),
            VmBinaryArithResult::NotScalar => None,
        }
    }

    fn radd(&self, lhs: Value<'v>, heap: Heap<'v>) -> Option<StarlarkResult<Value<'v>>> {
        match self.eval_binary_arith(VmArithOp::RAdd, lhs, heap) {
            VmBinaryArithResult::Applied(result) => Some(result),
            VmBinaryArithResult::NotScalar => None,
        }
    }

    fn sub(&self, other: Value<'v>, heap: Heap<'v>) -> StarlarkResult<Value<'v>> {
        match self.eval_binary_arith(VmArithOp::Sub, other, heap) {
            VmBinaryArithResult::Applied(result) => result,
            VmBinaryArithResult::NotScalar => Err(StarlarkError::new_other(IoError::other(
                constants::ERR_NOT_SCALAR_SUB,
            ))),
        }
    }
}

impl<H, I> VmOutboundPort for VmStarlarkRustAdapter<H, I>
where
    H: Clone + Debug + PartialEq + Eq + Send + Sync + 'static,
    I: Instruments + Debug + Send + Sync + 'static,
{
    fn evaluate_batch(&self, batch: VmBatchRequest<'_>) -> Result<VmBatchOutcomes, BindingError> {
        let VmAdapterState::Runtime(runtime) = &self.state else {
            return Err(connection::eval_err(VmAttrName(
                constants::ERR_MISSING_EVAL_CTX,
            )));
        };
        let globals_ref = &runtime.globals;
        let instruments = runtime.instruments.as_ref();
        instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(VmStarlarkRustAdapter.evaluate_batch)
            )),
            || {
                let libraries = self.evaluate_libraries(&batch.request.libraries)?;
                if batch.work_order.is_empty() {
                    return Ok(VmBatchOutcomes(Vec::new()));
                }
                let known = globals_ref
                    .names()
                    .map(|sym| String::from(sym.as_str()))
                    .chain(core::iter::once(String::from(constants::PARAMS_GLOBAL)))
                    .collect();
                let dialect = connection::starlark_dialect();
                let entries_ref = batch.request.entries.as_slice();
                let order_ref = batch.work_order;
                let worker_count = batch
                    .worker_count
                    .0
                    .max(1_usize)
                    .min(order_ref.len())
                    .min(constants::MAX_PARALLEL_WORKERS);
                let cursor = AtomicUsize::new(0_usize);
                let eval_slot = |slot: VmSlot| {
                    let Some(entry) = entries_ref.get(slot.0) else {
                        return VmEvalOutcome {
                            slot,
                            outcome: Err(connection::eval_err(VmAttrName(
                                constants::ERR_LIBRARY_SLOT,
                            ))),
                        };
                    };
                    let outcome = AstModule::parse(
                        entry.path.0.as_ref(),
                        String::from(entry.source.0.as_ref()),
                        &dialect,
                    )
                    .map_err(|err| connection::eval_err(VmAttrName(&err.to_string())))
                    .and_then(|ast| {
                        if let Some(first) = ast.lint(Some(&known)).first() {
                            return Err(connection::eval_err(VmAttrName(&first.to_string())));
                        }
                        self.evaluate_entry_ast(entry, ast, &libraries)
                    });
                    VmEvalOutcome { slot, outcome }
                };
                let outcomes = if worker_count <= 1_usize {
                    order_ref.iter().copied().map(eval_slot).collect()
                } else {
                    std::thread::scope(|scope| {
                        let handles: Vec<_> = core::iter::repeat_with(|| {
                            scope.spawn(|| {
                                core::iter::from_fn(|| {
                                    let work_pos = cursor.fetch_add(1_usize, Ordering::Relaxed);
                                    order_ref.get(work_pos).copied()
                                })
                                .map(eval_slot)
                                .collect::<Vec<VmEvalOutcome>>()
                            })
                        })
                        .take(worker_count)
                        .collect();
                        connection::collect_worker_handles(handles)
                    })
                };
                Ok(VmBatchOutcomes(outcomes))
            },
        )
    }
}
