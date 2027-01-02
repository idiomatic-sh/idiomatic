//! Composition root wiring validation, LPT scheduling, pure query-DSL evaluation, the Starlark VM adapter, and the `load` use case.

use crate::domain::dsl::concepts::ir_call::types::{
    ArgIdx, ArgNode, CallInput, DictEntry, NamedArg, RyoData,
};
use crate::domain::dsl::concepts::ir_call::view::ArgWalkView;
use crate::domain::dsl::concepts::ir_ids::types::{StarAttr, StarInt, TickCount};
use crate::domain::dsl::concepts::ir_ops::view::FaultView;
use crate::domain::dsl::concepts::value_dispatch::view::ValueDispatchView;
use crate::domain::dsl::constants as dsl_const;
use crate::domain::dsl::errors::DslError;
use crate::domain::dsl::types::{
    DslArithOp, DslArithOutcome, DslAttrLookup, DslByteBudget, DslVarNeed,
};
use crate::outbound::vm::types::{
    VmArgNode, VmArithOp, VmArithOutcome, VmAttrLookup, VmAttrName, VmBridgeError, VmByteEstimate,
    VmCallInput, VmGlobalEntry, VmHandleMeta, VmVarNeed,
};
use core::fmt::Debug;
use instrumentation::{Instruments, PointName};
use ryo::query::select::{NodeVar, Query};
use ryo_bindings::binding::interface::BindingServicePort;
use std::sync::Arc;

/// Translate a VM-layer `VmCallInput<'a, RyoData>` into a zero-copy borrowed `CallInput<'a>`.
fn to_dsl_call_input<'a>(input: &'a VmCallInput<'a, RyoData>) -> CallInput<'a> {
    let nodes = input
        .arena
        .iter()
        .map(|node| match node {
            VmArgNode::None => ArgNode::None,
            VmArgNode::BoolTrue => ArgNode::BoolTrue,
            VmArgNode::BoolFalse => ArgNode::BoolFalse,
            VmArgNode::Int(num) => ArgNode::Int(StarInt(num.0)),
            VmArgNode::Text(text) => ArgNode::Text(StarAttr(text.0)),
            VmArgNode::List(items) => {
                ArgNode::List(items.iter().map(|idx| ArgIdx(idx.0)).collect())
            }
            VmArgNode::Tuple(items) => {
                ArgNode::Tuple(items.iter().map(|idx| ArgIdx(idx.0)).collect())
            }
            VmArgNode::Dict(entries) => ArgNode::Dict(
                entries
                    .iter()
                    .map(|entry| DictEntry {
                        key: StarAttr(entry.key.0),
                        value: ArgIdx(entry.entry_val.0),
                    })
                    .collect(),
            ),
            VmArgNode::Handle(handle) => ArgNode::Ryo(handle),
        })
        .collect();
    let pos = input.positional.iter().map(|idx| ArgIdx(idx.0)).collect();
    let named = input
        .keywords
        .iter()
        .map(|entry| NamedArg {
            name: StarAttr(entry.key.0),
            value: ArgIdx(entry.arg.0),
        })
        .collect();
    CallInput { nodes, pos, named }
}

/// Produce all native DSL globals for the Starlark VM environment.
fn vm_globals() -> Vec<VmGlobalEntry<RyoData>> {
    ValueDispatchView(&RyoData::Select)
        .globals()
        .into_iter()
        .map(|entry| VmGlobalEntry {
            name: VmAttrName(entry.name.0),
            handle: entry.value,
        })
        .collect()
}

/// Return display label, variable allocation need, and native byte estimate for `handle`.
fn vm_handle_meta(handle: &RyoData) -> VmHandleMeta {
    let view = ValueDispatchView(handle);
    let var_need = match view.var_need() {
        DslVarNeed::Zero => VmVarNeed::Zero,
        DslVarNeed::One => VmVarNeed::One,
    };
    VmHandleMeta {
        display_label: VmAttrName(view.display_label().0),
        var_need,
        bytes: VmByteEstimate(view.estimate_bytes().0),
    }
}

/// Resolve attribute access on `handle`.
fn vm_resolve_attr(handle: &RyoData, attr: VmAttrName<'_>) -> VmAttrLookup<RyoData> {
    match ValueDispatchView(handle).resolve_attr(StarAttr(attr.0)) {
        DslAttrLookup::Found(next) => VmAttrLookup::Found(next),
        DslAttrLookup::Missing => VmAttrLookup::Missing,
    }
}

/// Zero-allocation preflight summing `ArgWalkView::estimate_bytes` across every positional and named call argument.
fn preflight_dsl_args(
    dsl_input: &CallInput<'_>,
    budget: DslByteBudget,
) -> Result<TickCount, DslError> {
    let walk = ArgWalkView(dsl_input);
    let mut total = 0_usize;
    for &idx in &dsl_input.pos {
        let rem = DslByteBudget(budget.0.saturating_sub(total));
        total = total.saturating_add(walk.estimate_bytes(idx, rem)?.0);
        if total > budget.0 {
            return Err(FaultView(StarAttr(dsl_const::ERR_NATIVE_BUDGET)).into_error());
        }
    }
    for entry in &dsl_input.named {
        let rem = DslByteBudget(budget.0.saturating_sub(total));
        total = total.saturating_add(walk.estimate_bytes(entry.value, rem)?.0);
        if total > budget.0 {
            return Err(FaultView(StarAttr(dsl_const::ERR_NATIVE_BUDGET)).into_error());
        }
    }
    Ok(TickCount(total))
}

/// Invoke `handle` with unpacked `input`, optional `new_var`, remaining native byte budget, and instruments.
fn vm_invoke<I>(
    handle: &RyoData,
    input: &VmCallInput<'_, RyoData>,
    new_var: NodeVar,
    budget: VmByteEstimate,
    instruments: &I,
) -> Result<RyoData, VmBridgeError>
where
    I: Instruments,
{
    let dsl_input = to_dsl_call_input(input);
    let start = instruments.enter(PointName::from(concat!(
        module_path!(),
        stringify!(::),
        stringify!(VmBridge.estimate_arg_bytes)
    )));
    let preflight = preflight_dsl_args(&dsl_input, DslByteBudget(budget.0));
    instruments.leave(start, &[]);
    let checked = preflight.map_err(|err| VmBridgeError(Box::from(err.to_string())))?;
    if checked.0 > budget.0 {
        return Err(VmBridgeError(Box::from(dsl_const::ERR_NATIVE_BUDGET)));
    }
    ValueDispatchView(handle)
        .invoke(&dsl_input, new_var, DslByteBudget(budget.0))
        .map_err(|err| VmBridgeError(Box::from(err.to_string())))
}

/// Evaluate binary arithmetic on `handle` and unpacked `operand` within `budget`.
fn vm_eval_arith(
    op: VmArithOp,
    handle: &RyoData,
    operand: &VmCallInput<'_, RyoData>,
    budget: VmByteEstimate,
) -> Result<VmArithOutcome<RyoData>, VmBridgeError> {
    let dsl_op = match op {
        VmArithOp::Add => DslArithOp::Add,
        VmArithOp::RAdd => DslArithOp::RAdd,
        VmArithOp::Sub => DslArithOp::Sub,
    };
    let dsl_operand = to_dsl_call_input(operand);
    ValueDispatchView(handle)
        .eval_arith(dsl_op, &dsl_operand, DslByteBudget(budget.0))
        .map(|outcome| match outcome {
            DslArithOutcome::Applied(next) => VmArithOutcome::Applied(next),
            DslArithOutcome::NotScalar => VmArithOutcome::NotScalar,
        })
        .map_err(|err| VmBridgeError(Box::from(err.to_string())))
}

/// Extract an `Arc`-shared canonical `Query` from an exported top-level `QUERY` handle.
fn vm_extract_query(handle: &RyoData) -> Result<Arc<Query>, VmBridgeError> {
    ValueDispatchView(handle)
        .extract_query_handle()
        .map(Arc::from)
        .map_err(|err| VmBridgeError(Box::from(err.to_string())))
}

/// Construct the canonical Starlark query-script loader bound to `instruments`.
#[must_use = "use the constructed loader to translate Starlark scripts into typed Ryo rules"]
pub fn new<I>(instruments: I) -> impl BindingServicePort
where
    I: Instruments + Debug + Send + Sync + 'static,
{
    let validator = crate::domain::validation::factory::new(instruments.clone());
    let schedule = crate::domain::schedule::factory::new(instruments.clone());
    let dsl = crate::domain::dsl::factory::new(instruments.clone());
    let vm = crate::outbound::vm::adapters::starlark_rust::factory::new(
        vm_globals(),
        vm_handle_meta,
        vm_resolve_attr,
        vm_invoke,
        vm_eval_arith,
        vm_extract_query,
        instruments.clone(),
    );
    let eval_svc = crate::application::eval::factory::new(schedule, dsl, vm, instruments.clone());
    crate::inbound::use_cases::load::factory::new(validator, eval_svc, instruments)
}
