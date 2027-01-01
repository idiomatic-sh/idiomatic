//! Behavioral unit proof and end-to-end DSL proof suites for `DslService`.

use super::concepts::ir_call::types::{ArgIdx, ArgNode, CallInput, RyoData};
use super::concepts::ir_expr::types::ExprVal;
use super::concepts::ir_handle::types::QueryHandle;
use super::concepts::ir_ids::types::StarAttr;
use super::concepts::value_dispatch::view::ValueDispatchView;
use super::concepts::value_text::constants as val_const;
use super::constants;
use super::errors::{DslError, DslFaultMessage};
use super::factory;
use super::interface::DslServicePort;
use super::types::{DslArithOp, DslAttrLookup, DslByteBudget, DslVarNeed};
use instrumentation::Off;
use ryo::query::select::{Expr, NodeVar, Query, Selector};

#[cfg(test)]
mod budget_guards;
#[cfg(test)]
mod budget_guards_cross;
#[cfg(test)]
mod budget_guards_ext;
#[cfg(test)]
mod dsl_features;
#[cfg(test)]
mod equiv;
#[cfg(test)]
mod guards;

/// Verify core DSL global discovery, attribute dispatch, query construction, and error refusal.
fn check(service: &impl DslServicePort) {
    let globals = service.globals().0;
    let Some(query_fn) = globals
        .iter()
        .find(|entry| entry.name == StarAttr("query"))
        .map(|entry| entry.value.clone())
    else {
        panic!("expected query global");
    };
    let DslAttrLookup::Found(ast_fn) =
        ValueDispatchView(&RyoData::Select).resolve_attr(StarAttr("ast"))
    else {
        panic!("expected select.ast attribute");
    };
    assert_eq!(ValueDispatchView(&ast_fn).var_need(), DslVarNeed::One);
    let ast_call = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("ident"))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    let root_var = NodeVar::scoped(0_usize.into(), 1_usize.into());
    let cap = DslByteBudget(32_usize * 1024_usize * 1024_usize);
    let sel_val = match ValueDispatchView(&ast_fn).invoke(&ast_call, root_var, cap) {
        Ok(val) => val,
        Err(err) => panic!("unexpected selector error: {err}"),
    };
    let query_call = CallInput {
        nodes: vec![ArgNode::Ryo(&sel_val)],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    let query_val = match ValueDispatchView(&query_fn).invoke(&query_call, NodeVar::root(), cap) {
        Ok(val) => val,
        Err(err) => panic!("unexpected query error: {err}"),
    };
    assert_eq!(
        ValueDispatchView(&query_val).extract_query_handle(),
        Ok(QueryHandle::from(Query::of(
            Selector::ast("ident").bind(root_var)
        )))
    );
    assert_eq!(
        ValueDispatchView(&RyoData::Select).extract_query_handle(),
        Err(DslError::Fault(DslFaultMessage(Box::from(
            constants::ERR_EXPECTED_QUERY_VALUE
        ))))
    );
}

#[test]
fn dsl_service_evaluates_select_and_query() {
    assert!(
        align_of::<RyoData>() <= 8_usize,
        "RyoData must stay <= 8-byte aligned for Starlark bump heap compatibility"
    );
    let service = factory::new(Off);
    check(&service);
}

#[test]
fn call_input_node_and_eval_arith_refuse_missing_indices_loudly() {
    let empty = CallInput {
        nodes: Vec::new(),
        pos: Vec::new(),
        named: Vec::new(),
    };
    assert!(matches!(
        empty.node(ArgIdx(0_usize)),
        Err(DslError::Fault(msg)) if msg.0.as_ref() == val_const::ERR_INVALID_ARG_IDX
    ));
    let expr = RyoData::from(ExprVal::from(Expr::num(1_i64)));
    assert_eq!(
        ValueDispatchView(&expr).eval_arith(
            DslArithOp::Add,
            &empty,
            DslByteBudget(32_usize * 1024_usize * 1024_usize),
        ),
        Err(DslError::Fault(DslFaultMessage(Box::from(
            val_const::ERR_MISSING_ARITH_OPERAND
        ))))
    );
}
