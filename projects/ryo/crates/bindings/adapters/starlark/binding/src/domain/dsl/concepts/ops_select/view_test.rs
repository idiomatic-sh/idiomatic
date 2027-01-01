//! Behavioral proof for `OpsSelectView`.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput, RyoData, SelectMethod};
use super::super::ir_handle::types::StarLang;
use super::super::ir_ids::types::{StarAttr, TickCount};
use super::view::OpsSelectView;
use ryo::query::select::{NodeVar, Selector};

#[test]
fn builds_lang_scope_from_select_lang() {
    let input = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("rust"))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    assert_eq!(
        OpsSelectView(&input).invoke_select(
            SelectMethod::Lang,
            NodeVar::root(),
            DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
        ),
        Ok(RyoData::from(StarLang {
            scope: Selector::lang("rust"),
            payload_bytes: TickCount(68_usize),
        }))
    );
}

#[test]
fn select_lang_enforces_exact_len_plus_64_budget_boundary_directly() {
    let input = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("rust"))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    let exact_ok = OpsSelectView(&input).invoke_select(
        SelectMethod::Lang,
        NodeVar::root(),
        DslByteBudget(68_usize),
    );
    assert_eq!(
        exact_ok,
        Ok(RyoData::from(StarLang {
            scope: Selector::lang("rust"),
            payload_bytes: TickCount(68_usize),
        }))
    );
    let one_byte_short = OpsSelectView(&input).invoke_select(
        SelectMethod::Lang,
        NodeVar::root(),
        DslByteBudget(67_usize),
    );
    assert!(
        matches!(&one_byte_short, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET),
        "select.lang('rust') with budget=67 (between len+24=28 and len+64=68) must reject inside per-op guard, got {one_byte_short:?}"
    );
}
