//! Unit tests for [`SyntaxPrefixProgram`] snapshot and validated restore.
use super::interface::PrefixSnapshotServicePort;
use super::types::{
    BytePredicateSnapshot, MatcherIndex, MatcherPlanSnapshot, OptionalEdges, OptionalMatcherIndex,
    OptionalNodeBinding, PatternRegIndex, PrefixConditionSnapshot, PrefixDedupSnapshot,
    PrefixFingerprintValue, PrefixMatcherSnapshot, PrefixMaterializeModeSnapshot,
    PrefixNodeBindingSnapshot, PrefixOutColSnapshot, PrefixPhysicalColSnapshot, PrefixTextIndex,
    SnapshotBytes, SnapshotWord, SyntaxPrefixSnapshot,
};
use crate::compare::types::LiteralWord;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixCondition, PrefixMatcher, SyntaxPrefixProgram,
};
use crate::prepare::concepts::snapshot::types::PreparedRestoreFault;
use crate::prepare::concepts::step_snapshot::types::PoolEncoder;
use crate::prepare::concepts::{prefix_pattern_snapshot, step_snapshot};
use crate::prepare::types::{
    BoundNode, Consumers, Gate, NodeProfile, RowFailure, StepScope, StepSummary, StopDeps,
    StopFlags, SubjectScope,
};
use crate::steps::types::RelationInput;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

/// Build one minimal [`BoundNode`] so `restore_prefix` can recompute the topology fingerprint.
fn dummy_bound_node() -> BoundNode {
    BoundNode {
        call: OperatorCall::Base(RelationInput::from(0_u32)),
        shape: Shape::from(Vec::new()),
        inputs: Vec::new(),
        sources: Vec::new(),
        scope: SubjectScope::AllRows,
        summary: StepSummary {
            gate: Gate::Always,
            fails: RowFailure::Never,
            columns: Box::new([]),
            tests: Box::new([]),
        },
        consumers: Consumers::Unused,
        consumer_count: Count::from(0_usize),
        producers: Vec::new(),
        source_shapes: Vec::new(),
        binding: None,
        fault: None,
        lifetime: StepScope::PerFile,
        profile: NodeProfile::default(),
        stop_flags: StopFlags(0_u8),
        stop_deps: StopDeps::None,
    }
}

#[test]
fn prefix_snapshot_rebuilds_dispatch_and_rejects_bad_bindings() {
    let mut snap = SyntaxPrefixSnapshot {
        prefix_fingerprint: PrefixFingerprintValue(42_u64),
        kind_words: vec![SnapshotWord(10_u64)],
        byte_predicates: vec![BytePredicateSnapshot::Eq(SnapshotBytes(b"foo".to_vec()))],
        const_texts: vec![SnapshotBytes(b"tag".to_vec())],
        matchers: vec![PrefixMatcherSnapshot {
            tree_relation: RelationInput::from(0_u32),
            edges_input: OptionalEdges::Absent,
            matcher_plan: MatcherPlanSnapshot::SingleNode {
                required_kinds: vec![SnapshotWord(10_u64)],
                condition: PrefixConditionSnapshot::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        }],
        node_bindings: vec![OptionalNodeBinding::Bound(PrefixNodeBindingSnapshot {
            bound_matcher: MatcherIndex(0_u32),
            bound_output: vec![
                PrefixOutColSnapshot::Tree(PatternRegIndex(0_u8), PrefixPhysicalColSnapshot::Id),
                PrefixOutColSnapshot::ConstText(PrefixTextIndex(0_u32)),
            ],
            bound_dedup: PrefixDedupSnapshot::None,
            bound_mode: PrefixMaterializeModeSnapshot::Direct,
        })],
        node_matchers: vec![OptionalMatcherIndex::Matcher(MatcherIndex(0_u32))],
    };

    let nodes = [dummy_bound_node()];
    let kit = Recorder::default();
    let owner = super::factory::new(
        step_snapshot::factory::new(kit.clone()),
        prefix_pattern_snapshot::factory::new(kit.clone()),
        kit.clone(),
    );
    let restored = owner
        .restore_prefix(snap.clone(), &[], &[], &nodes)
        .expect("valid prefix restores");
    assert_eq!(restored.kind_offsets.len(), 2_usize);
    assert_eq!(restored.kind_entries.len(), 1_usize);
    assert_ne!(restored.fingerprint.0, 0_u64);
    assert_ne!(restored.fingerprint.0, 42_u64);

    let mut pools = PoolEncoder::default();

    let round_tripped = owner.snapshot_prefix(&restored, &mut pools);
    snap.prefix_fingerprint = PrefixFingerprintValue(restored.fingerprint.0);
    assert_eq!(round_tripped, snap);
    let recorded = kit.snapshot().unwrap();
    let points = &recorded.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::prepare::concepts::prefix_snapshot::service::snapshot_prefix"].calls,
        1
    );

    let mut bad = snap;
    bad.node_bindings = vec![OptionalNodeBinding::Bound(PrefixNodeBindingSnapshot {
        bound_matcher: MatcherIndex(0_u32),
        bound_output: vec![PrefixOutColSnapshot::ConstText(PrefixTextIndex(99_u32))],
        bound_dedup: PrefixDedupSnapshot::None,
        bound_mode: PrefixMaterializeModeSnapshot::Direct,
    })];
    assert_eq!(
        owner.restore_prefix(bad, &[], &[], &nodes).unwrap_err(),
        PreparedRestoreFault::InvalidPrefixIndex
    );
}

#[test]
fn single_kind_matcher_survives_encoding_and_rejects_unmatched_nodes() {
    let kit = Off;
    check(&super::factory::new(
        step_snapshot::factory::new(kit),
        prefix_pattern_snapshot::factory::new(kit),
        kit,
    ));
}

/// Require the captured word and flags to survive both edges of the prefix contract.
fn check(service: &impl PrefixSnapshotServicePort) {
    let runtime = SyntaxPrefixProgram {
        kind_words_snapshot: Box::new([LiteralWord(31)]),
        matchers: Box::new([PrefixMatcher {
            relation: RelationInput::from(0_u32),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::new([LiteralWord(31)]),
                condition: PrefixCondition::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        }]),
        ..SyntaxPrefixProgram::default()
    };
    let mut stored = SyntaxPrefixSnapshot {
        prefix_fingerprint: PrefixFingerprintValue(0),
        kind_words: vec![SnapshotWord(31)],
        byte_predicates: Vec::new(),
        const_texts: Vec::new(),
        matchers: vec![PrefixMatcherSnapshot {
            tree_relation: RelationInput::from(0_u32),
            edges_input: OptionalEdges::Absent,
            matcher_plan: MatcherPlanSnapshot::SingleNode {
                required_kinds: vec![SnapshotWord(31)],
                condition: PrefixConditionSnapshot::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        }],
        node_bindings: Vec::new(),
        node_matchers: Vec::new(),
    };
    assert_eq!(service.snap_matchers(&runtime.matchers), stored.matchers);
    assert_eq!(
        service.snapshot_prefix(&runtime, &mut PoolEncoder::default()),
        stored
    );
    assert_eq!(
        service
            .restore_prefix(stored.clone(), &[], &[], &[])
            .map(|prefix| prefix.kind_words_snapshot),
        Ok(vec![LiteralWord(31)].into_boxed_slice())
    );
    stored.node_bindings.push(OptionalNodeBinding::Absent);
    assert_eq!(
        service
            .restore_prefix(stored, &[], &[], &[])
            .map(|prefix| prefix.kind_words_snapshot),
        Err(PreparedRestoreFault::InvalidNodeCount)
    );
}
