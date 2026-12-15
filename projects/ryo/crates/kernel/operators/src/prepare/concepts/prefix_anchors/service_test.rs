//! Unit proofs for `prefix_anchors::service` multi-anchor plan construction and hop ordering.
#![cfg(test)]
use super::interface::PrefixAnchorsServicePort;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::schema::{BuiltPattern, NodeBindings, PrefixCompiler};
use crate::prepare::concepts::prefix::schema::{ChainLink, ChainState, CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{AnchorPlan, AnchorWeight, NodeCheck, TreePattern};
use crate::prepare::concepts::prefix::types::{
    HopOp, PrefixAtom, PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol,
    PrefixReg,
};
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::types::BoundGraph;
use instrumentation::Off;
use ryo_tree::tree_read::types::Presence;

#[test]
fn builds_bidirectional_anchor_plans_preferring_upward_parent_hops() {
    check(&super::factory::new(
        Off,
        crate::prepare::concepts::prefix_fields::factory::new(Off),
    ));
}

fn check(owner: &impl PrefixAnchorsServicePort) {
    let parent_kind = LiteralWord(10);
    let child_kind = LiteralWord(20);
    let chain = parent_child(parent_kind, child_kind);
    verify_hops(owner, &chain);
    let mut single = chain;
    single.regs.truncate(1);
    single.links.clear();
    single.edges_rel = None;
    single.output_cols = Box::new([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]);
    let anchored = BuiltPattern {
        pattern: TreePattern {
            nodes: Box::new([NodeCheck {
                required_kinds: Box::new([parent_kind]),
                ..prefix_fields::always_node_check()
            }]),
            anchors: Box::new([AnchorPlan {
                anchor: PrefixReg(0),
                hops: Box::new([]),
                branch_weight: AnchorWeight(0),
            }]),
            emit_regs: Box::new([PrefixReg(0)]),
            axes: Box::new([]),
            guards: Box::new([]),
            checks: Box::new([]),
            child_counts: Box::new([]),
            upstream_text_kinds: Box::new([]),
            upstream_text_fields: Box::new([]),
            rhs_text_kinds: Box::new([]),
            rhs_text_fields: Box::new([]),
            upstream_all_spans: Presence::Absent,
            rhs_all_spans: Presence::Absent,
        },
        remapped_output: single.output_cols.clone(),
    };
    let expected = Lowering::Compiled(anchored);
    assert_eq!(owner.build_tree_pattern(&single), expected);
    single.regs[0].expr = CompiledExpr::True;
    assert_eq!(owner.build_tree_pattern(&single), Lowering::Declined);
    let graph = BoundGraph::default();
    let empty = Box::<[LiteralWord]>::default();
    let words = Box::<[LiteralWord]>::from([child_kind, parent_kind]);
    assert_eq!(
        owner
            .finalize_program(
                &graph,
                &[],
                PrefixCompiler::default(),
                NodeBindings::default()
            )
            .kind_words_snapshot,
        empty
    );
    assert_eq!(
        owner
            .finalize_program(
                &graph,
                &[20_u64.into(), 10_u64.into()],
                PrefixCompiler::default(),
                NodeBindings::default()
            )
            .kind_words_snapshot,
        words
    );
}

fn parent_child(parent_kind: LiteralWord, child_kind: LiteralWord) -> ChainState {
    ChainState {
        elements_rel: Some(0.into()),
        edges_rel: Some(1.into()),
        regs: vec![
            RegState {
                expr: CompiledExpr::Atom(PrefixAtom::KindEq(parent_kind)),
                field: prefix_fields::field_always(),
                must_have_parent: Presence::Absent,
                reads_base_text: Presence::Absent,
                unfiltered_text_source: Presence::Absent,
            },
            RegState {
                expr: CompiledExpr::Atom(PrefixAtom::KindEq(child_kind)),
                field: prefix_fields::field_always(),
                must_have_parent: Presence::Present,
                reads_base_text: Presence::Absent,
                unfiltered_text_source: Presence::Absent,
            },
        ],
        links: vec![ChainLink::ParentChild {
            parent: PrefixReg(0),
            child: PrefixReg(1),
        }],
        guards: Vec::new(),
        checks: Vec::new(),
        child_counts: Vec::new(),
        upstream_text_kinds: Vec::new(),
        upstream_text_fields: Vec::new(),
        rhs_text_kinds: Vec::new(),
        rhs_text_fields: Vec::new(),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
        output_cols: Box::new([PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    }
}

fn verify_hops(owner: &impl PrefixAnchorsServicePort, chain: &ChainState) {
    let Lowering::Compiled(built) = owner.build_tree_pattern(chain) else {
        panic!("expected tree pattern")
    };
    assert_eq!(built.pattern.anchors.len(), 2_usize);
    assert_eq!(built.pattern.anchors[0].anchor, PrefixReg(0));
    assert_eq!(
        built.pattern.anchors[0].hops.as_ref(),
        &[HopOp::ToChild {
            from: PrefixReg(0),
            target: PrefixReg(1),
        }]
    );
    assert_eq!(built.pattern.anchors[1].anchor, PrefixReg(1));
    assert_eq!(
        built.pattern.anchors[1].hops.as_ref(),
        &[HopOp::ToParent {
            from: PrefixReg(1),
            target: PrefixReg(0),
        }]
    );
    assert!(built.pattern.anchors[1].branch_weight < built.pattern.anchors[0].branch_weight);
    assert_eq!(built.pattern.emit_regs.as_ref(), &[PrefixReg(1)]);
    assert_eq!(
        built.remapped_output.as_ref(),
        &[PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]
    );
}
