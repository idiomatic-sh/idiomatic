//! Unit proofs for `prefix_anchors::service` multi-anchor plan construction and hop ordering.
#![cfg(test)]
use super::interface::PrefixAnchorsServicePort as _;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::schema::{ChainLink, ChainState, CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::{
    HopOp, PrefixAtom, PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol,
    PrefixReg,
};
use crate::prepare::concepts::prefix_fields::service::field_always;
use crate::prepare::service::PrepareService;
use instrumentation::Off;
use ryo_tree::tree_read::types::Presence;

#[test]
fn builds_bidirectional_anchor_plans_preferring_upward_parent_hops() {
    let parent_kind = LiteralWord(10);
    let child_kind = LiteralWord(20);
    let chain = ChainState {
        elements_rel: Some(0.into()),
        edges_rel: Some(1.into()),
        regs: vec![
            RegState {
                expr: CompiledExpr::Atom(PrefixAtom::KindEq(parent_kind)),
                field: field_always(),
                must_have_parent: Presence::Absent,
                reads_base_text: Presence::Absent,
                unfiltered_text_source: Presence::Absent,
            },
            RegState {
                expr: CompiledExpr::Atom(PrefixAtom::KindEq(child_kind)),
                field: field_always(),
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
    };
    let owner = PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        Off,
    );
    let built = owner.build_tree_pattern(&chain).expect("built pattern");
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
