//! Behavioral proof for `MaterializeView` including broken-invariant failure proofs.

use super::super::super::errors::DslError;
use super::super::ir_handle::types::{
    AppliedPred, BranchHandle, BranchMetaHandle, BranchSealKind, SelectorSeed, SelectorStep,
    StarAxis, StarBranch, StarBranchKey, StarBranchMeta, StarPath, StarSelector, StarStage,
    StepHandle, StepSlot,
};
use super::super::ir_ids::types::{StarText, TickCount};
use super::super::value_text::constants as val_const;
use super::view::MaterializeView;
use ryo::query::select::{Branch, Kinds, NodeVar, Selector, ValueMod};

#[test]
fn materializes_persistent_chain_with_nested_branch() {
    let root = NodeVar::root();
    let child = NodeVar::root();
    let branch_target = StarSelector {
        step: StepHandle::from(SelectorStep::Seed(SelectorSeed::Ast {
            kinds: Kinds::one("ident"),
            var: child,
            preds: vec![AppliedPred::Text(ValueMod::exact(StarText(Box::from(
                "eval",
            ))))],
        })),
        stage: StarStage::Ast,
        cursor_var: child,
        primary_var: child,
        node_count: TickCount(1_usize),
        cond_count: TickCount(0_usize),
        field_count: TickCount(0_usize),
        payload_bytes: TickCount(128_usize),
        step_bytes: TickCount(128_usize),
    };
    let branch = BranchHandle::from(StarBranch {
        meta: BranchMetaHandle::from(StarBranchMeta {
            axis: StarAxis::Field(StarText(Box::from("callee"))),
            path: StarPath::Direct,
        }),
        seal: BranchSealKind::Default,
        root_key: StarBranchKey::Auto,
        target: branch_target,
        root_var: child,
    });
    let seed = StepHandle::from(SelectorStep::Seed(SelectorSeed::Ast {
        kinds: Kinds::one("call"),
        var: root,
        preds: Vec::new(),
    }));
    let sel = StarSelector {
        step: StepHandle::from(SelectorStep::HasBranch { prev: seed, branch }),
        stage: StarStage::Ast,
        cursor_var: root,
        primary_var: root,
        node_count: TickCount(2_usize),
        cond_count: TickCount(0_usize),
        field_count: TickCount(0_usize),
        payload_bytes: TickCount(256_usize),
        step_bytes: TickCount(128_usize),
    };
    let expected = Selector::ast("call").bind(root).has(Branch::field(
        "callee",
        Selector::ast("ident").bind(child).text("eval"),
    ));
    assert_eq!(
        MaterializeView(&sel).materialize().expect("valid selector"),
        expected
    );
}

#[test]
fn refuses_broken_empty_root_or_branch_step_slots() {
    let root = NodeVar::root();
    let broken_root = StarSelector {
        step: StepHandle(StepSlot::Empty),
        stage: StarStage::Ast,
        cursor_var: root,
        primary_var: root,
        node_count: TickCount(1_usize),
        cond_count: TickCount(0_usize),
        field_count: TickCount(0_usize),
        payload_bytes: TickCount(128_usize),
        step_bytes: TickCount(128_usize),
    };
    assert!(matches!(
        MaterializeView(&broken_root).materialize(),
        Err(DslError::Fault(msg)) if msg.0.as_ref() == val_const::ERR_MATERIALIZE_STACK
    ));

    let broken_branch = BranchHandle::from(StarBranch {
        meta: BranchMetaHandle::from(StarBranchMeta {
            axis: StarAxis::Child,
            path: StarPath::Direct,
        }),
        seal: BranchSealKind::Default,
        root_key: StarBranchKey::Auto,
        target: broken_root,
        root_var: root,
    });
    let seed = StepHandle::from(SelectorStep::Seed(SelectorSeed::Ast {
        kinds: Kinds::one("call"),
        var: root,
        preds: Vec::new(),
    }));
    let broken_parent = StarSelector {
        step: StepHandle::from(SelectorStep::HasBranch {
            prev: seed,
            branch: broken_branch,
        }),
        stage: StarStage::Ast,
        cursor_var: root,
        primary_var: root,
        node_count: TickCount(2_usize),
        cond_count: TickCount(0_usize),
        field_count: TickCount(0_usize),
        payload_bytes: TickCount(256_usize),
        step_bytes: TickCount(128_usize),
    };
    assert!(matches!(
        MaterializeView(&broken_parent).materialize(),
        Err(DslError::Fault(msg)) if msg.0.as_ref() == val_const::ERR_MATERIALIZE_STACK
    ));
}
