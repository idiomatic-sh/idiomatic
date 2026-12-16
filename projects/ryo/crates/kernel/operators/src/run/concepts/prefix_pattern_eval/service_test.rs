//! Unit proofs for `run::concepts::prefix_pattern_eval::service` rarest-kind anchor execution.
#![cfg(test)]
use super::interface::PrefixPatternEvalServicePort;
use super::types::{AnchorBudget, PatternState};
use crate::compare::types::LiteralWord;
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHitOffset, PrefixScratch,
};
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, AnchorWeight, FieldCondition, HopOp, MatcherPlan, NodeCheck, PatternKindDispatch,
    PrefixCondition, PrefixFingerprint, PrefixMatcher, PrefixMatcherId, PrefixReg,
    SyntaxPrefixProgram, TreePattern,
};
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort as _;
use crate::run::types::{PrefixPassInput, TextCarriage};
use instrumentation::recording::Recorder;
use ryo_table::table::types::{CellWord, Count, Offset, Position};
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
    let pass = crate::run::concepts::prefix_match::factory::new(kit.clone(), tree.lookup().clone());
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
    assert_eq!(entry.calls, 3);
    assert_eq!(entry.counts["positions_out"], 2);
}

fn check(
    owner: &impl PrefixPatternEvalServicePort,
    program: &SyntaxPrefixProgram,
    input: &PrefixPassInput<'_>,
    scratch: &mut PrefixScratch,
) {
    let mut state = PatternState::from(&mut *scratch);
    owner.prescreen_pattern_matchers(program, input, 3.into(), Presence::Absent, &mut state);
    assert_eq!(state.states[0].status, MatcherEvalStatus::PendingOwn);
    assert_eq!(state.pattern_active.as_slice(), []);
    owner.eval_pending_matcher(
        program,
        PrefixMatcherId(0),
        input,
        AnchorBudget::AtMost(0.into()),
        &mut state,
    );
    assert_eq!(state.states[0].status, MatcherEvalStatus::PendingOwn);
    assert_eq!(state.hit_positions.len(), 0);
    owner.eval_pending_matcher(
        program,
        PrefixMatcherId(0),
        input,
        AnchorBudget::Unbounded,
        &mut state,
    );
    assert_eq!(state.states[0].status, MatcherEvalStatus::HitsOwn);
    assert_eq!(
        state.hit_positions.as_slice(),
        [Position::from(1_u32), Position::from(2_u32)]
    );
    owner.eval_pending_matcher(
        program,
        PrefixMatcherId(0),
        input,
        AnchorBudget::Unbounded,
        &mut state,
    );
    assert_eq!(state.hit_positions.len(), 2);
}

#[test]
fn select_rarest_anchor_breaks_ties_and_declines_missing_registers() {
    let kit = Recorder::default();
    let tree = crate::builder::empty_tree();
    let owner =
        crate::run::concepts::prefix_match::factory::new(kit.clone(), tree.lookup().clone());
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
    let owner = crate::run::concepts::prefix_match::factory::new(
        Recorder::default(),
        tree.lookup().clone(),
    );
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
