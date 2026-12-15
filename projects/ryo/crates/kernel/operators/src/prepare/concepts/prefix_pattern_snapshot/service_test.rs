//! Unit proofs for [`super::service`] tree-pattern snapshot and bounds checks.
use super::interface::PrefixPatternSnapshotServicePort;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, AnchorWeight, FieldCondition, NodeCheck, PrefixAtom, PrefixCondition,
    PrefixPredicateId, PrefixReg, TreePattern,
};
use crate::prepare::concepts::prefix_snapshot::types::{
    AnchorPlanSnapshot, BranchWeight, FieldConditionSnapshot, NodeCheckFlags, NodeCheckSnapshot,
    OptionalSeed, PatternDemandSnapshot, PatternRegIndex, PredicateIndex, PrefixAtomSnapshot,
    PrefixConditionSnapshot, SnapshotWord, TreePatternSnapshot,
};
use crate::prepare::concepts::snapshot::types::PreparedRestoreFault;
use instrumentation::recording::Recorder;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

#[test]
fn tree_pattern_snapshot_round_trips_and_rejects_bad_registers() {
    let kit = Recorder::default();
    let owner = super::factory::new(kit.clone());
    check(&owner);
    let recorded = kit.snapshot().unwrap();
    let points = &recorded.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryo_operators::prepare::concepts::prefix_pattern_snapshot::service::snap_tree_pattern"].calls,1);
}

/// Compare runtime and encoded forms without using one conversion as the other’s oracle.
fn check(owner: &impl PrefixPatternSnapshotServicePort) {
    let cond = PrefixConditionSnapshot::All(vec![PrefixAtomSnapshot::Text(PredicateIndex(0_u32))]);
    let expected = PrefixCondition::All(Box::new([PrefixAtom::Text(PrefixPredicateId(0))]));
    assert_eq!(
        owner.restore_condition(cond.clone(), Count::from(1_usize)),
        Ok(expected.clone())
    );
    assert_eq!(owner.snap_condition(&expected), cond);
    assert_eq!(
        owner.restore_condition(cond, Count::from(0_usize)),
        Err(PreparedRestoreFault::InvalidPrefixIndex)
    );

    let pat = TreePatternSnapshot {
        reg_nodes: vec![NodeCheckSnapshot {
            kinds: vec![SnapshotWord(1_u64)],
            cond: PrefixConditionSnapshot::Always,
            field_cond: FieldConditionSnapshot::Negative {
                words: Vec::new(),
                matches_empty: Presence::Absent,
            },
            flags: NodeCheckFlags {
                must_have_parent: Presence::Absent,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
            seed_matcher: OptionalSeed::Absent,
        }],
        axis_specs: Vec::new(),
        pattern_guards: Vec::new(),
        witness_checks: Vec::new(),
        count_specs: Vec::new(),
        anchor_plans: vec![AnchorPlanSnapshot {
            anchor_reg: PatternRegIndex(0_u8),
            hop_ops: Vec::new(),
            weight: BranchWeight(1_u8),
        }],
        emitted_regs: vec![PatternRegIndex(0_u8)],
        demands: PatternDemandSnapshot {
            upstream_text_kinds: Vec::new(),
            upstream_text_fields: Vec::new(),
            rhs_text_kinds: Vec::new(),
            rhs_text_fields: Vec::new(),
            upstream_all_spans: Presence::Absent,
            rhs_all_spans: Presence::Absent,
        },
    };
    let expected_pattern = TreePattern {
        nodes: Box::new([NodeCheck {
            required_kinds: Box::new([LiteralWord(1)]),
            condition: PrefixCondition::Always,
            field: FieldCondition::Negative {
                words: Box::new([]),
                matches_empty: Presence::Absent,
            },
            must_have_parent: Presence::Absent,
            reads_base_text: Presence::Absent,
            needs_text: Presence::Absent,
            needs_span: Presence::Absent,
            seed: None,
        }]),
        axes: Box::new([]),
        guards: Box::new([]),
        checks: Box::new([]),
        child_counts: Box::new([]),
        anchors: Box::new([AnchorPlan {
            anchor: PrefixReg(0),
            hops: Box::new([]),
            branch_weight: AnchorWeight(1),
        }]),
        emit_regs: Box::new([PrefixReg(0)]),
        upstream_text_kinds: Box::new([]),
        upstream_text_fields: Box::new([]),
        rhs_text_kinds: Box::new([]),
        rhs_text_fields: Box::new([]),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
    };
    assert_eq!(owner.snap_tree_pattern(&expected_pattern), pat);
    assert_eq!(
        owner.restore_tree_pattern(pat.clone(), Count::from(0_usize), Count::from(0_usize)),
        Ok(expected_pattern)
    );
    let mut bad = pat;
    bad.emitted_regs = vec![PatternRegIndex(7_u8)];
    assert_eq!(
        owner.restore_tree_pattern(bad, Count::from(0_usize), Count::from(0_usize)),
        Err(PreparedRestoreFault::InvalidPrefixRegister)
    );
}
