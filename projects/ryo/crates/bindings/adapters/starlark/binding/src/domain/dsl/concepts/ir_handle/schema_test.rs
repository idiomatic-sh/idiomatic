//! Stack-safety and shared-tail integrity proofs for iterative `StepSlot::drop`.

use super::super::ir_ids::types::TickCount;
use super::super::materialize::view::MaterializeView;
use super::types::{
    BranchHandle, BranchMetaHandle, BranchSealKind, SelectorSeed, SelectorStep, StarAxis,
    StarBoundary, StarBranch, StarBranchKey, StarBranchMeta, StarPath, StarSelector, StarStage,
    StepHandle,
};
use ryo::query::select::{Kinds, NodeVar, Selector};
use std::thread::Builder;

fn seed_selector(root: NodeVar) -> StarSelector {
    StarSelector {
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
    }
}

fn verify_shared_tail_drop(root: NodeVar) {
    let mut base = seed_selector(root);
    for _ in 0_usize..5_000_usize {
        base.step = StepHandle::from(SelectorStep::Boundary {
            prev: base.step.clone(),
            boundary: StarBoundary::Last,
        });
    }
    let mut fork = base.clone();
    for _ in 0_usize..5_000_usize {
        fork.step = StepHandle::from(SelectorStep::Boundary {
            prev: fork.step.clone(),
            boundary: StarBoundary::First,
        });
    }
    drop(fork);
    let materialized = MaterializeView(&base)
        .materialize()
        .expect("shared tail stays intact after dropping fork");
    let mut expected = Selector::ast("ident").bind(root);
    for _ in 0_usize..5_000_usize {
        expected = expected.is_last();
    }
    assert_eq!(materialized, expected);
    drop(base);
}

fn build_linear_chain(root: NodeVar) -> StarSelector {
    let mut linear = seed_selector(root);
    for _ in 0_usize..10_000_usize {
        linear.step = StepHandle::from(SelectorStep::Boundary {
            prev: linear.step.clone(),
            boundary: StarBoundary::First,
        });
    }
    linear
}

fn build_binary_branching_graph(root: NodeVar) -> StarSelector {
    let mut nested = seed_selector(root);
    for _ in 0_usize..2_000_usize {
        nested.step = StepHandle::from(SelectorStep::Boundary {
            prev: nested.step.clone(),
            boundary: StarBoundary::First,
        });
        let branch = BranchHandle::from(StarBranch {
            meta: BranchMetaHandle::from(StarBranchMeta {
                axis: StarAxis::Child,
                path: StarPath::Direct,
            }),
            seal: BranchSealKind::Default,
            root_key: StarBranchKey::Auto,
            target: nested,
            root_var: root,
        });
        let mut parent = seed_selector(root);
        parent.step = StepHandle::from(SelectorStep::Boundary {
            prev: parent.step.clone(),
            boundary: StarBoundary::Last,
        });
        nested = StarSelector {
            step: StepHandle::from(SelectorStep::HasBranch {
                prev: parent.step.clone(),
                branch,
            }),
            ..parent
        };
    }
    nested
}

#[test]
fn drops_ten_thousand_node_chain_shared_tails_and_nested_branches_on_small_stack() {
    let handle = Builder::new()
        .stack_size(256_usize * 1024_usize)
        .spawn(|| {
            let root = NodeVar::root();
            drop(build_linear_chain(root));
            verify_shared_tail_drop(root);
            drop(build_binary_branching_graph(root));
        })
        .expect("spawn small-stack thread");
    handle
        .join()
        .expect("iterative drop must not overflow a 256 KiB stack");
}
