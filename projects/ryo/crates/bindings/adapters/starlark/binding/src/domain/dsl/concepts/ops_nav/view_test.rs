//! Behavioral proof for `OpsNavView`.

use super::super::super::constants;
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput, NavMethodKind};
use super::super::ir_ids::types::StarAttr;
use super::types::NavAxisPlan;
use super::view::OpsNavView;
use ryo::query::select::NodeVar;

#[test]
fn resolves_field_navigation_plan() {
    let input = CallInput {
        nodes: vec![ArgNode::Text(StarAttr("callee"))],
        pos: vec![ArgIdx(0_usize)],
        named: Vec::new(),
    };
    let root = NodeVar::root();
    let plan = OpsNavView(&input)
        .resolve_nav_verb_plan(
            NavMethodKind::Field,
            root,
            root,
            DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
        )
        .expect("field nav plan");
    assert_eq!(plan.axis, NavAxisPlan::Field(StarAttr("callee")));
}
