//! Behavioral proof for `OpsSelectorView`.

use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{BoundaryMethod, CallInput, RyoData, SelectorMethod};
use super::super::ir_handle::types::{
    SelectorSeed, SelectorStep, StarSelector, StarStage, StepHandle,
};
use super::super::ir_ids::types::TickCount;
use super::super::materialize::view::MaterializeView;
use super::view::OpsSelectorView;
use ryo::query::select::{Kinds, NodeVar, Selector};

#[test]
fn applies_boundary_method_onto_star_selector() {
    let root = NodeVar::root();
    let sel = StarSelector {
        step: StepHandle::from(SelectorStep::Seed(SelectorSeed::Ast {
            kinds: Kinds::one("ident"),
            var: root,
            preds: Vec::new(),
        })),
        stage: StarStage::Ast,
        cursor_var: root,
        primary_var: root,
        node_count: TickCount(1_usize),
        cond_count: TickCount(0_usize),
        field_count: TickCount(0_usize),
        payload_bytes: TickCount(128_usize),
        step_bytes: TickCount(128_usize),
    };
    let empty = CallInput {
        nodes: Vec::new(),
        pos: Vec::new(),
        named: Vec::new(),
    };
    let Ok(RyoData::Selector(out)) = OpsSelectorView(&empty).invoke_selector(
        &sel,
        SelectorMethod::Boundary(BoundaryMethod::First),
        root,
        DslByteBudget(1_024_usize * 1024_usize),
    ) else {
        panic!("expected Selector output");
    };
    assert_eq!(out.node_count, TickCount(2_usize));
    assert_eq!(
        MaterializeView(out.as_ref())
            .materialize()
            .expect("valid selector"),
        Selector::ast("ident").bind(root).is_first()
    );
}
