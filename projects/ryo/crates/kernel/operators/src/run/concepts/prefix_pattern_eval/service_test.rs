//! Unit proofs for `run::concepts::prefix_pattern_eval::service` rarest-kind anchor execution.
#![cfg(test)]
use super::interface::{PatternFileServicePort as _, PrefixPatternEvalServicePort};
use super::types::{AnchorBudget, PatternState};
use crate::compare::types::LiteralWord;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::OpenFileBytes;
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHitOffset, PrefixScratch,
};
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, AnchorWeight, FieldCondition, HopOp, MatcherPlan, NodeCheck, PatternKindDispatch,
    PrefixCondition, PrefixFingerprint, PrefixMatcher, PrefixMatcherId, PrefixReg,
    SyntaxPrefixProgram, TreePattern,
};
use crate::prepare::concepts::prefix::types::{PrefixDedup, UnionBranch};
use crate::prepare::types::PlanInput;
use crate::prepare::types_test as prepared;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort as _;
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::concepts::prefix_union::interface::{
    PrefixUnionServicePort, PrefixUnionWriterServicePort as _,
};
use crate::run::concepts::prefix_union::types::UnionMaterialize;
use crate::run::concepts::{prefix_match, prefix_materialize, prefix_union, row_groups};
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Recording;
use crate::run::types::FileBuffers;
use crate::run::types::NativeExtent;
use crate::run::types::{PrefixPassInput, TextCarriage};
use instrumentation::Off;
use instrumentation::recording::{Recorder, Snapshot};
use ryo_table::table::types::{CellWord, Count, Offset, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;

fn build_parent_child_pattern() -> TreePattern {
    TreePattern {
        nodes: Box::from([
            NodeCheck {
                required_kinds: Box::from([LiteralWord(101)]),
                condition: PrefixCondition::Always,
                field: FieldCondition::default(),
                must_have_parent: Presence::Absent,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
                seed: None,
            },
            NodeCheck {
                required_kinds: Box::from([LiteralWord(102)]),
                condition: PrefixCondition::Always,
                field: FieldCondition::Positive {
                    words: Box::from([LiteralWord(201)]),
                    matches_empty: Presence::Absent,
                },
                must_have_parent: Presence::Present,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
                seed: None,
            },
        ]),
        axes: Box::new([]),
        guards: Box::new([]),
        checks: Box::new([]),
        child_counts: Box::new([]),
        anchors: Box::from([
            AnchorPlan {
                anchor: PrefixReg(0),
                hops: Box::from([HopOp::ToChild {
                    from: PrefixReg(0),
                    target: PrefixReg(1),
                }]),
                branch_weight: AnchorWeight(4),
            },
            AnchorPlan {
                anchor: PrefixReg(1),
                hops: Box::from([HopOp::ToParent {
                    from: PrefixReg(1),
                    target: PrefixReg(0),
                }]),
                branch_weight: AnchorWeight(1),
            },
        ]),
        emit_regs: Box::from([PrefixReg(0), PrefixReg(1)]),
        upstream_text_kinds: Box::new([]),
        upstream_text_fields: Box::new([]),
        rhs_text_kinds: Box::new([]),
        rhs_text_fields: Box::new([]),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
    }
}

fn union_writer<'a, W, S, R>(
    owner: &'a W,
    frame: &'a mut FileBuffers<S>,
    resources: &'a mut R,
) -> W::Writer<'a, S, R>
where
    W: PrefixUnionServicePort,
    R: FileResourcesServicePort,
    S: WorkerTablesServicePort,
{
    W::Writer::from((owner, FrameLoan(&mut *frame), resources))
}

#[test]
fn eval_pending_matcher_defers_over_budget_and_then_finds_parent_child_pair() {
    let source = b"fn x".to_vec();
    let mut tree = crate::builder::empty_tree();
    let sink = tree.writer(Count::from(4_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.enter_node(1_u16.into(), 0_u16.into(), Offset::from(0));
    sink.token(2_u16.into(), 1_u16.into(), Offset::from(3), Offset::from(4));
    sink.leave_node(Offset::from(4));
    sink.leave_node(Offset::from(4));
    let _done = sink.finished();

    let pattern = build_parent_child_pattern();
    let program = SyntaxPrefixProgram {
        fingerprint: PrefixFingerprint(99),
        kind_words_snapshot: Box::new([]),
        kind_offsets: Box::new([]),
        kind_entries: Box::new([]),
        pattern_dispatch: PatternKindDispatch::default(),
        predicates: Box::new([]),
        texts: Box::new([]),
        matchers: Box::from([PrefixMatcher {
            relation: 0.into(),
            edges_relation: Some(1.into()),
            plan: MatcherPlan::TreePattern(Box::new(pattern)),
        }]),
        node_to_binding: Box::new([]),
        node_to_matcher: Box::new([]),
    };
    let mut scratch = PrefixScratch {
        file_epoch: PrefixEpoch(1),
        states: vec![MatcherFileState {
            epoch: PrefixEpoch(1),
            status: MatcherEvalStatus::PendingOwn,
            hit_start: PrefixHitOffset(0),
            hit_end: PrefixHitOffset(0),
        }],
        pattern_active: vec![PrefixMatcherId(0)],
        ..PrefixScratch::default()
    };
    let kind_words = [
        CellWord::from(100_u64),
        CellWord::from(101_u64),
        CellWord::from(102_u64),
    ];
    let field_words = [CellWord::from(200_u64), CellWord::from(201_u64)];
    let text_kinds = [
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
    ];
    let kit = Recorder::default();
    let pass = prefix_match::factory::new(kit.clone(), tree.lookup().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from(source.as_slice()),
        kind_words: &kind_words,
        field_words: &field_words,
        text_kinds: &text_kinds,
    };
    check(
        &super::factory::new(kit.clone(), pass, walk),
        &program,
        &input,
        &mut scratch,
    );
    let recording = kit.snapshot().unwrap();
    let entry = &recording.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_pattern_eval::service::eval_pending_matcher"];
    assert_eq!(entry.calls, 4);
    assert_eq!(entry.outcomes["Failed"], 1);
    assert_eq!(entry.counts["positions_out"], 2);
}

fn check_absent_kind<W>(owner: &W, program: &SyntaxPrefixProgram, input: &PrefixPassInput<'_>)
where
    W: PrefixPatternEvalServicePort,
{
    let mut missing = program.matchers[0].clone();
    let MatcherPlan::TreePattern(pattern) = &mut missing.plan else {
        panic!("expected a tree pattern")
    };
    pattern.nodes[1].required_kinds = Box::from([LiteralWord(999)]);
    let missing_program = SyntaxPrefixProgram {
        fingerprint: PrefixFingerprint(101),
        predicates: program.predicates.clone(),
        matchers: Box::from([missing.clone(), missing]),
        ..SyntaxPrefixProgram::default()
    };
    let mut scratch = PrefixScratch {
        file_epoch: PrefixEpoch(3),
        states: [
            MatcherEvalStatus::PendingOwn,
            MatcherEvalStatus::PendingWhole,
        ]
        .map(|status| MatcherFileState {
            epoch: PrefixEpoch(3),
            status,
            ..MatcherFileState::default()
        })
        .to_vec(),
        pattern_active: vec![PrefixMatcherId(1), PrefixMatcherId(0)],
        hit_positions: vec![Position::from(2_u32)],
        ..PrefixScratch::default()
    };
    let mut state = PatternState::from(&mut scratch);
    W::File::from((owner, &mut state)).prescreen_pattern_matchers(
        &missing_program,
        input,
        3.into(),
        Presence::Absent,
    );
    assert_eq!(state.pattern_active.as_slice(), []);
    let [own, whole] = state.states else {
        panic!("the matcher count changed during prescreening")
    };
    assert_eq!(own.status, MatcherEvalStatus::EmptyOwn);
    assert_eq!(whole.status, MatcherEvalStatus::EmptyWhole);
    assert_eq!(state.hit_positions.as_slice(), [Position::from(2_u32)]);
}

fn check<W>(
    owner: &W,
    program: &SyntaxPrefixProgram,
    input: &PrefixPassInput<'_>,
    scratch: &mut PrefixScratch,
) where
    W: PrefixPatternEvalServicePort<Kit = Recorder>,
{
    assert_eq!(owner.observer(), &Recording(Snapshot::default()));
    let mut state = PatternState::from(&mut *scratch);
    let drained = Vec::<PrefixMatcherId>::new();
    assert_ne!(state.pattern_active, &drained);
    W::File::from((owner, &mut state)).prescreen_pattern_matchers(
        program,
        input,
        3.into(),
        Presence::Absent,
    );
    assert_eq!(state.pattern_active, &drained);
    assert_eq!(state.states[0].status, MatcherEvalStatus::PendingOwn);
    let mut malformed = SyntaxPrefixProgram {
        fingerprint: PrefixFingerprint(100),
        matchers: program.matchers.clone(),
        ..SyntaxPrefixProgram::default()
    };
    let MatcherPlan::TreePattern(pattern) = &mut malformed.matchers[0].plan else {
        panic!("expected the parent-child pattern");
    };
    pattern.anchors = Box::new([]);
    assert_eq!(
        W::File::from((owner, &mut state)).eval_pending_matcher(
            &malformed,
            PrefixMatcherId(0),
            input,
            AnchorBudget::Unbounded,
        ),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(state.states[0].status, MatcherEvalStatus::PendingOwn);
    assert_eq!(state.hit_positions.as_slice(), []);
    assert_eq!(
        W::File::from((owner, &mut state)).eval_pending_matcher(
            program,
            PrefixMatcherId(0),
            input,
            AnchorBudget::AtMost(0.into()),
        ),
        Ok(())
    );
    assert_eq!(state.states[0].status, MatcherEvalStatus::PendingOwn);
    assert_eq!(state.hit_positions.len(), 0);
    assert_eq!(
        W::File::from((owner, &mut state)).eval_pending_matcher(
            program,
            PrefixMatcherId(0),
            input,
            AnchorBudget::Unbounded,
        ),
        Ok(())
    );
    assert_eq!(state.states[0].status, MatcherEvalStatus::HitsOwn);
    assert_eq!(
        state.hit_positions.as_slice(),
        [Position::from(1_u32), Position::from(2_u32)]
    );
    assert_eq!(
        W::File::from((owner, &mut state)).eval_pending_matcher(
            program,
            PrefixMatcherId(0),
            input,
            AnchorBudget::Unbounded,
        ),
        Ok(())
    );
    assert_eq!(state.hit_positions.len(), 2);
    let observed = owner
        .observer()
        .snapshot()
        .expect("worker recording closed");
    let point = &observed.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_pattern_eval::service::eval_pending_matcher"];
    assert_eq!(point.calls, 4);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.counts["positions_out"], 2);
    check_absent_kind(owner, program, input);
}

#[test]
fn select_rarest_anchor_breaks_ties_and_declines_missing_registers() {
    let kit = Recorder::default();
    let tree = crate::builder::empty_tree();
    let owner = prefix_match::factory::new(kit.clone(), tree.lookup().clone());
    let mut pattern = build_parent_child_pattern();
    let choose = |candidate: &TreePattern| {
        owner
            .select_rarest_anchor(
                candidate,
                &[],
                PrefixEpoch(1),
                Presence::Present,
                &[2.into(), 2.into()],
            )
            .map(|choice| choice.plan.anchor)
    };
    assert_eq!(choose(&pattern), Ok(PrefixReg(1)));
    pattern.anchors[0].anchor = PrefixReg(9);
    assert_eq!(choose(&pattern), Err(OperatorFault::WrongBinding));
    pattern.anchors = Box::new([]);
    assert_eq!(choose(&pattern), Err(OperatorFault::WrongBinding));
    let recording = kit.snapshot().unwrap();
    let points = &recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::run::concepts::prefix_match::service::select_rarest_anchor"].calls,
        3
    );
}

#[test]
fn fused_anchor_uses_only_hits_from_the_current_epoch_and_extent() {
    let tree = crate::builder::empty_tree();
    let owner = prefix_match::factory::new(Recorder::default(), tree.lookup().clone());
    let mut pattern = build_parent_child_pattern();
    pattern.nodes[0].seed = Some(PrefixMatcherId(0));
    let states = [MatcherFileState {
        epoch: PrefixEpoch(3),
        status: MatcherEvalStatus::HitsOwn,
        hit_start: PrefixHitOffset(7),
        hit_end: PrefixHitOffset(8),
    }];
    let choose = |epoch, extent| {
        owner
            .select_rarest_anchor(&pattern, &states, epoch, extent, &[8.into(), 2.into()])
            .unwrap()
            .plan
            .anchor
    };
    assert_eq!(choose(PrefixEpoch(3), Presence::Present), PrefixReg(0));
    assert_eq!(choose(PrefixEpoch(3), Presence::Absent), PrefixReg(1));
    assert_eq!(choose(PrefixEpoch(4), Presence::Present), PrefixReg(1));
}

pub(in crate::run::concepts) fn invalid_anchor_plan() -> MatcherPlan {
    let mut malformed = build_parent_child_pattern();
    malformed.anchors[0].anchor = PrefixReg(9);
    MatcherPlan::TreePattern(Box::new(malformed))
}

#[test]
fn speculative_anchor_fault_keeps_the_node_pending_and_preserves_prior_hits() {
    let kit = Recorder::default();
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[(); 2].map(|()| crate::test_dispatch::numeric_shape(1)),
        Vec::new(),
        kit.clone(),
    )
    .unwrap();

    work.input.extent = NativeExtent::Own;
    let prefix = &mut prepared::edit_graph(&mut work.plan).prefix;
    prefix.node_to_matcher = Box::new([Some(PrefixMatcherId(0))]);
    prefix.matchers = Box::new([PrefixMatcher {
        relation: 0.into(),
        edges_relation: Some(1.into()),
        plan: invalid_anchor_plan(),
    }]);
    let file = work
        .worker
        .frame_mut()
        .scratch
        .prefix
        .get_or_insert_default()
        .as_mut();
    file.evaluated_fingerprint = prefix.fingerprint;
    file.states = vec![MatcherFileState {
        epoch: file.file_epoch,
        status: MatcherEvalStatus::PendingOwn,
        ..Default::default()
    }];
    file.hit_positions.push(Position::from(3_u32));
    let prior = file.hit_positions.clone();
    // Only Present proves emptiness and lets the stop policy prune this node.
    assert_eq!(
        file_run::new(&mut work.worker, &mut work.input, &mut work.context)
            .is_known_empty(&work.plan, work.node),
        Presence::Absent
    );
    let after = work
        .worker
        .frame_mut()
        .scratch
        .prefix
        .get_or_insert_default()
        .as_mut();
    assert_eq!(after.states[0].status, MatcherEvalStatus::PendingOwn);
    assert_eq!(after.hit_positions, prior);
    let recording = kit.snapshot().unwrap();
    let entry = &recording.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_pattern_eval::service::eval_pending_matcher"];
    assert_eq!(entry.outcomes["Failed"], 1);
}

fn matcher(plan: MatcherPlan) -> PrefixMatcher {
    PrefixMatcher {
        relation: 0.into(),
        edges_relation: Some(1.into()),
        plan,
    }
}

#[test]
fn bad_anchor_errors_during_speculation_and_union_materialization_while_empty_is_valid() {
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[(); 2].map(|()| crate::test_dispatch::numeric_shape(1)),
        Vec::new(),
        Off,
    )
    .unwrap();
    let valid = build_parent_child_pattern();
    let branch = UnionBranch {
        matcher: PrefixMatcherId(1),
        output: Box::new([]),
        dedup: PrefixDedup::None,
    };
    prepared::edit_graph(&mut work.plan).prefix.matchers = Box::new([
        matcher(MatcherPlan::TreePattern(Box::new(valid))),
        matcher(invalid_anchor_plan()),
        matcher(MatcherPlan::Union(Box::new([branch.clone()]))),
    ]);
    let program = &work.plan.as_ref().prefix;
    let buffers = work.worker.frame_mut();
    let file = buffers.scratch.prefix.get_or_insert_default().as_mut();
    initialize_pending_matchers(file, program);
    let input = PrefixPassInput {
        tree: work.input.tree.as_ref(),
        source: OpenFileBytes::from([].as_slice()),
        kind_words: &[],
        field_words: &[],
        text_kinds: &[],
    };
    let kit = Recorder::default();
    let pass = prefix_match::factory::new(kit.clone(), work.input.tree.lookup().clone());
    let walk = crate::run::concepts::prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
    let patterns = super::factory::new(kit.clone(), pass.clone(), walk);
    let groups = row_groups::factory::new(kit.clone(), ProjectWriter::default());
    let tables = prefix_materialize::factory::new(
        kit.clone(),
        pass,
        patterns.clone(),
        groups,
        crate::run::concepts::writers::factory::new(kit.clone()),
    );
    let unions = prefix_union::factory::new(
        kit.clone(),
        patterns.clone(),
        tables,
        crate::run::concepts::writers::factory::new(kit.clone()),
    );
    assert_eq!(
        probe_first(
            &patterns,
            program,
            &input,
            &mut PatternState::from(&mut *file)
        ),
        Ok(())
    );
    assert_eq!(file.states[0].status, MatcherEvalStatus::EmptyOwn);
    assert_eq!(
        unions.eval_pending_union(
            program,
            PrefixMatcherId(2),
            &input,
            0.into(),
            &mut PatternState::from(&mut *file)
        ),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(file.states[1].status, MatcherEvalStatus::PendingOwn);
    assert_eq!(file.states[2].status, MatcherEvalStatus::PendingOwn);
    let before = file.hit_positions.clone();
    let columns = HitColumns {
        tree: input.tree,
        kind_words: &[],
        field_words: &[],
        text_kinds: &[],
    };
    let ctx = UnionMaterialize {
        program: &work.plan,
        node: work.node,
        branches: &[branch],
        extent: NativeExtent::Own,
        file: 0.into(),
    };
    assert!(matches!(
        union_writer(&unions, buffers, &mut work.context).materialize_union(&ctx, &columns),
        Err(OperatorFault::WrongBinding)
    ));
    let restored = buffers.scratch.prefix.as_ref().unwrap();
    assert_eq!(restored.hit_positions, before);
    let recording = kit.snapshot().unwrap();
    let entry = &recording.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_pattern_eval::service::eval_pending_matcher"];
    assert_eq!(entry.outcomes["Failed"], 2);
}

fn initialize_pending_matchers(file: &mut PrefixScratch, program: &SyntaxPrefixProgram) {
    file.evaluated_fingerprint = program.fingerprint;
    file.states = vec![
        MatcherFileState {
            epoch: file.file_epoch,
            status: MatcherEvalStatus::PendingOwn,
            ..Default::default()
        };
        program.matchers.len()
    ];
}

fn probe_first<W>(
    worker: &W,
    program: &SyntaxPrefixProgram,
    input: &PrefixPassInput<'_>,
    file: &mut PatternState<'_>,
) -> Result<(), OperatorFault>
where
    W: PrefixPatternEvalServicePort,
{
    W::File::from((worker, file)).eval_pending_matcher(
        program,
        PrefixMatcherId(0),
        input,
        AnchorBudget::AtMost(0.into()),
    )
}
