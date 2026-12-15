//! Unit proofs for [`super::service`] tree-pattern snapshot and bounds checks.

use super::interface::PatternSnapshots as _;
use super::service::PatternSnapshotService;
use crate::prepare::concepts::prefix_snapshot::types::{
    AnchorPlanSnapshot, BranchWeight, FieldConditionSnapshot, NodeCheckFlags, NodeCheckSnapshot,
    OptionalSeed, PatternDemandSnapshot, PatternRegIndex, PredicateIndex, PrefixAtomSnapshot,
    PrefixConditionSnapshot, SnapshotWord, TreePatternSnapshot,
};
use crate::prepare::concepts::snapshot::types::PreparedRestoreFault;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

#[test]
fn tree_pattern_snapshot_round_trips_and_rejects_bad_registers() {
    let kit = instrumentation::recording::Recorder::default();
    let owner = PatternSnapshotService::new(kit.clone());
    let cond = PrefixConditionSnapshot::All(vec![PrefixAtomSnapshot::Text(PredicateIndex(0_u32))]);
    let restored_cond = owner
        .restore_condition(cond.clone(), Count::from(1_usize))
        .expect("valid cond");
    assert_eq!(owner.snap_condition(&restored_cond), cond);
    assert_eq!(
        owner
            .restore_condition(cond, Count::from(0_usize))
            .unwrap_err(),
        PreparedRestoreFault::InvalidPrefixIndex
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
    let restored = owner
        .restore_tree_pattern(pat.clone(), Count::from(0_usize), Count::from(0_usize))
        .expect("valid pattern");

    assert_eq!(owner.snap_tree_pattern(&restored), pat);
    let recorded = kit.snapshot().unwrap();
    let points = &recorded.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryo_operators::prepare::concepts::prefix_pattern_snapshot::service::snap_tree_pattern"].calls,1);

    let mut bad = pat;
    bad.emitted_regs = vec![PatternRegIndex(7_u8)];
    assert_eq!(
        owner
            .restore_tree_pattern(bad, Count::from(0_usize), Count::from(0_usize))
            .unwrap_err(),
        PreparedRestoreFault::InvalidPrefixRegister
    );
}
