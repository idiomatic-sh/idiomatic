//! Behavioral proof for `GlobalsView`.

use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput, GlobalFn, RyoData};
use super::super::ir_expr::types::{ModifierOp, ModifierPayload};
use super::super::ir_ids::types::StarInt;
use super::view::GlobalsView;
use ryo::query::select::NodeVar;

#[test]
fn builds_modifier_global_values() {
    let input = CallInput {
        nodes: vec![ArgNode::Int(StarInt(3_i64))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    assert_eq!(
        GlobalsView(&input).invoke_global(
            GlobalFn::Mod(ModifierOp::Gt),
            NodeVar::root(),
            DslByteBudget(1_024_usize * 1024_usize),
        ),
        Ok(RyoData::Modifier(
            ModifierOp::Gt,
            Box::new(ModifierPayload::Number(StarInt(3_i64))),
        ))
    );
}
