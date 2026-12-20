//! Unit proofs for `run::concepts::prefix_pattern_walk::service` CSR traversal and span validation.
#![cfg(test)]
use super::interface::PrefixPatternWalkServicePort;
use super::types::{PatternEvalCtx, WalkOutcome};
use crate::compare::types::{Comparator, LiteralWord};
use crate::file_resources::types::OpenFileBytes;
use crate::operands::types::ExistsMark;
use crate::prefix::types::{PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::prepare::concepts::prefix::types::FieldCondition;
use crate::prepare::concepts::prefix::types::{
    AxisPatternDir, CheckPolarity, ExistentialCheck, MatcherPlan, NodeCheck, PatternChildOrdinal,
    PatternGuard, PatternKindDispatch, PrefixCondition, PrefixDispatchOffset, PrefixMatcher,
    PrefixMatcherId, PrefixReg, SyntaxPrefixProgram, TreePattern,
};
use crate::run::concepts::prefix_match::types::EvalOutcome;
use crate::run::types::{PrefixPassInput, TextCarriage};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{CellWord, Count, Offset, Position};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText, Presence};
use std::ops::ControlFlow::{Break, Continue};

#[test]
fn guards_and_all_spans_validation_respect_ordinals_and_invalid_spans() {
    let source = b"ab".to_vec();
    let mut tree = crate::run_factory::empty_tree();
    let sink = tree.writer(Count::from(4_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.token(1_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(1));
    sink.token(
        1_u16.into(),
        0_u16.into(),
        Offset::from(1),
        Offset::from(99),
    );
    sink.leave_node(Offset::from(2));
    let _done = sink.finished();

    let mut regs =
        [Position::from(0_u32); crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS];
    regs[0] = Position::from(1_u32);
    regs[1] = Position::from(2_u32);
    let guards = [
        PatternGuard::RegNe(PrefixReg(0), PrefixReg(1)),
        PatternGuard::OrdinalCmp(PrefixReg(1), PrefixReg(0), Comparator::Greater),
        PatternGuard::OrdinalLit(PrefixReg(0), Comparator::Equal, PatternChildOrdinal(0)),
    ];
    let kind_words = [CellWord::from(10_u64), CellWord::from(11_u64)];
    let text_kinds = [TextCarriage::Omitted, TextCarriage::Carries];
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from(source.as_slice()),
        kind_words: &kind_words,
        field_words: &[],
        text_kinds: &text_kinds,
    };
    let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
    let traversal = super::factory::new(Off, pass);
    let guard_ctx = PatternEvalCtx {
        predicates: &[],
        input: &input,
        is_own: Presence::Present,
        limit: Position::from(3_u32),
        has_embedded: Presence::Absent,
        file_epoch: PrefixEpoch(1),
    };
    assert_eq!(
        traversal.eval_guards(&guard_ctx, &guards, &[], &regs),
        EvalOutcome::Match
    );
    let restricted = PatternEvalCtx {
        limit: Position::from(2_u32),
        has_embedded: Presence::Present,
        ..guard_ctx
    };
    assert_eq!(
        traversal.visible_positions(&restricted, &regs[..2]),
        &[Position::from(1_u32)]
    );
    assert_eq!(
        traversal.visible_positions(&guard_ctx, &regs[..2]),
        &regs[..2]
    );
    let ctx = PatternEvalCtx {
        predicates: &[],
        input: &input,
        is_own: Presence::Present,
        limit: Position::from(3_u32),
        has_embedded: Presence::Absent,
        file_epoch: PrefixEpoch(1),
    };
    let mut scratch = PrefixScratch {
        file_epoch: PrefixEpoch(1),
        ..PrefixScratch::default()
    };
    assert_eq!(
        traversal.validate_all_spans(&ctx, &mut scratch.span_epochs),
        WalkOutcome::Fallback
    );
    assert_eq!(scratch.span_epochs.all_spans_invalid_own, PrefixEpoch(1));
    check_axis_fallback(&traversal, &ctx);
}

fn check_axis_fallback(service: &impl PrefixPatternWalkServicePort, frame: &PatternEvalCtx<'_>) {
    let domain = NodeCheck {
        required_kinds: Box::from([]),
        condition: PrefixCondition::Always,
        field: FieldCondition::default(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Present,
        needs_text: Presence::Present,
        needs_span: Presence::Absent,
        seed: None,
    };
    let outer = Position::from(2_u32);
    let mut stack = crate::prefix::types::PositionStack(vec![outer]);
    {
        let mut steps = service.axis(
            frame,
            0.into(),
            AxisPatternDir::Descendant,
            &domain,
            ExistsMark::Unmarked,
            &mut stack,
        );
        assert_eq!(steps.next(), Some(Continue(Position::from(1_u32))));
        assert_eq!(steps.next(), Some(Break(WalkOutcome::Fallback)));
        assert_eq!(steps.next(), None);
    }
    assert_eq!(stack, [outer]);
    // Stopping after the first match leaves the invalid second span untouched.
    assert_eq!(
        service
            .axis(
                frame,
                0.into(),
                AxisPatternDir::Descendant,
                &domain,
                ExistsMark::Marked,
                &mut stack
            )
            .collect::<Vec<_>>(),
        [Continue(Position::from(1_u32))]
    );
    assert_eq!(stack, [outer]);
}

#[test]
fn resolve_pattern_dispatch_rebuilds_on_changed_words_and_borrows_exact_matches() {
    let kit = Recorder::default();
    let tree = crate::run_factory::empty_tree();
    let pass = crate::run::concepts::prefix_match::factory::new(kit.clone(), tree.lookup().clone());
    let service = super::factory::new(kit.clone(), pass);
    let program = SyntaxPrefixProgram {
        kind_words_snapshot: Box::from([LiteralWord(12)]),
        pattern_dispatch: PatternKindDispatch {
            matcher_node_base: Box::from([PrefixDispatchOffset(0)]),
            ..PatternKindDispatch::default()
        },
        ..SyntaxPrefixProgram::default()
    };
    let mut cache = PrefixKindDispatch::default();
    for word in [10_u64, 11] {
        let resolved =
            service.resolve_pattern_dispatch(&program, &[CellWord::from(word)], &mut cache);
        assert!(!std::ptr::eq(resolved, &raw const program.pattern_dispatch));
        assert_eq!(cache.kind_words, [LiteralWord(word)]);
    }
    // A repeated vocabulary must preserve the populated dispatch. A rebuild
    // from this empty matcher list would erase the marker.
    cache.pattern_dispatch.matcher_node_base = Box::from([PrefixDispatchOffset(0)]);
    let reused = service.resolve_pattern_dispatch(&program, &[CellWord::from(11_u64)], &mut cache);
    assert_eq!(
        reused.matcher_node_base.as_ref(),
        &[PrefixDispatchOffset(0)]
    );
    assert!(!std::ptr::eq(reused, &raw const program.pattern_dispatch));
    let exact = service.resolve_pattern_dispatch(&program, &[CellWord::from(12_u64)], &mut cache);
    assert!(std::ptr::eq(exact, &raw const program.pattern_dispatch));
    assert_eq!(cache.kind_words, [LiteralWord(11)]);
    let recording = kit.snapshot().unwrap();
    let points = &recording.threads[&std::thread::current().id()].points;
    let point =
        "ryo_operators::run::concepts::prefix_pattern_walk::service::resolve_pattern_dispatch";
    assert_eq!(points[point].calls, 4);
}

#[test]
fn axis_expands_siblings_before_descending_and_restores_the_outer_stack() {
    let mut tree = crate::run_factory::empty_tree();
    write_siblings(&mut tree);
    let words = [
        CellWord::from(10_u64),
        CellWord::from(11_u64),
        CellWord::from(12_u64),
    ];
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from(b"ab".as_slice()),
        kind_words: &words,
        field_words: &[],
        text_kinds: &[],
    };
    let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
    let traversal = super::factory::new(Off, pass);
    let walker = PatternEvalCtx {
        predicates: &[],
        input: &input,
        is_own: Presence::Present,
        limit: Position::from(5_u32),
        has_embedded: Presence::Absent,
        file_epoch: PrefixEpoch(1),
    };
    let domain = NodeCheck {
        required_kinds: Box::from([]),
        condition: PrefixCondition::Always,
        field: FieldCondition::default(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        needs_text: Presence::Absent,
        needs_span: Presence::Absent,
        seed: None,
    };
    check_leaf_and_single_steps(&traversal, &walker, &domain);
    // Node rows precede token rows in the finished tree.
    let [root, left, right, first, last] = [0_u32, 1, 2, 3, 4].map(Position::from);
    let mut stack = crate::prefix::types::PositionStack(vec![left]);
    assert_eq!(
        traversal
            .axis(
                &walker,
                root,
                AxisPatternDir::Descendant,
                &domain,
                ExistsMark::Unmarked,
                &mut stack
            )
            .collect::<Vec<_>>(),
        [left, right, last, first].map(Continue)
    );
    assert_eq!(stack, [left]);
    assert_eq!(
        traversal
            .axis(
                &walker,
                root,
                AxisPatternDir::Descendant,
                &domain,
                ExistsMark::Marked,
                &mut stack
            )
            .collect::<Vec<_>>(),
        [Continue(left)]
    );
    assert_eq!(
        traversal
            .axis(
                &walker,
                last,
                AxisPatternDir::NearestAncestor,
                &domain,
                ExistsMark::Unmarked,
                &mut stack
            )
            .collect::<Vec<_>>(),
        [Continue(right)]
    );
    {
        let mut partially_read = traversal.axis(
            &walker,
            root,
            AxisPatternDir::Descendant,
            &domain,
            ExistsMark::Unmarked,
            &mut stack,
        );
        assert_eq!(partially_read.nth(1), Some(Continue(right)));
    }
    assert_eq!(stack, [left]);
}

fn check_leaf_and_single_steps(
    service: &impl PrefixPatternWalkServicePort,
    frame: &PatternEvalCtx<'_>,
    domain: &NodeCheck,
) {
    let [root, left, right, first, last] = [0_u32, 1, 2, 3, 4].map(Position::from);
    // The outer node has a child. Popping it while exhausting a leaf would emit that child.
    for (direction, start, expected) in [
        (AxisPatternDir::Descendant, last, &[][..]),
        (AxisPatternDir::Child, last, &[]),
        (AxisPatternDir::Parent, last, &[right]),
        (AxisPatternDir::Parent, root, &[]),
        (AxisPatternDir::Ancestor, first, &[left, root]),
        (AxisPatternDir::NearestAncestor, first, &[left]),
        (AxisPatternDir::NextSibling, left, &[right]),
        (AxisPatternDir::NextSibling, right, &[]),
        (AxisPatternDir::PreviousSibling, right, &[left]),
        (AxisPatternDir::PreviousSibling, left, &[]),
    ] {
        let mut stack = crate::prefix::types::PositionStack(vec![left]);
        let actual = service
            .axis(
                frame,
                start,
                direction,
                domain,
                ExistsMark::Unmarked,
                &mut stack,
            )
            .collect::<Vec<_>>();
        assert_eq!(
            actual,
            expected.iter().copied().map(Continue).collect::<Vec<_>>(),
            "{direction:?} from {start:?}"
        );
        assert_eq!(stack, [left]);
    }
}

/// Write two sibling nodes with one token each.
fn write_siblings(tree: &mut impl TreeReadServicePort) {
    let sink = tree.writer(Count::from(5_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    for start in [0_u32, 1] {
        sink.enter_node(1_u16.into(), 0_u16.into(), Offset::from(start));
        sink.token(
            2_u16.into(),
            0_u16.into(),
            Offset::from(start),
            Offset::from(start + 1),
        );
        sink.leave_node(Offset::from(start + 1));
    }
    sink.leave_node(Offset::from(2));
    let _done = sink.finished();
}

/// The whole-tree child axis includes attached segment roots. File-only walks end at the host.
#[test]
fn embedded_root_is_visible_only_to_the_whole_tree_child_axis() {
    let mut tree = crate::run_factory::empty_tree();
    let writer = tree.writer(3.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(1.into(), 0.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    let embedded = writer.embed(
        0.into(),
        EmbeddedText {
            text: "a".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer.enter_node(2.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let _tree = writer.finished();
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from(b"a".as_slice()),
        kind_words: &[10.into(), 11.into(), 12.into()],
        field_words: &[],
        text_kinds: &[],
    };
    let domain = NodeCheck {
        required_kinds: Box::from([]),
        condition: PrefixCondition::Always,
        field: FieldCondition::default(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        needs_text: Presence::Absent,
        needs_span: Presence::Absent,
        seed: None,
    };
    let children = |is_own, limit| {
        let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
        let traversal = super::factory::new(Off, pass);
        let walker = PatternEvalCtx {
            predicates: &[],
            input: &input,
            is_own,
            limit,
            has_embedded: Presence::Present,
            file_epoch: PrefixEpoch(1),
        };
        traversal
            .axis(
                &walker,
                0.into(),
                AxisPatternDir::Child,
                &domain,
                ExistsMark::Unmarked,
                &mut crate::prefix::types::PositionStack::default(),
            )
            .collect::<Vec<_>>()
    };
    assert_eq!(
        children(Presence::Present, embedded.0),
        [Continue(1.into())]
    );
    assert_eq!(
        children(Presence::Absent, 3.into()),
        [Continue(1.into()), Continue(embedded.0)]
    );
}

#[test]
fn walk_uses_the_supplied_tree_lookup_for_the_current_extent() {
    let mut tree = crate::run_factory::empty_tree();
    write_siblings(&mut tree);
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from(b"ab".as_slice()),
        kind_words: &[10.into(), 11.into(), 12.into()],
        field_words: &[20.into()],
        text_kinds: &[
            TextCarriage::Omitted,
            TextCarriage::Omitted,
            TextCarriage::Carries,
        ],
    };
    let frame = PatternEvalCtx {
        predicates: &[],
        input: &input,
        is_own: Presence::Present,
        limit: 4.into(),
        has_embedded: Presence::Present,
        file_epoch: PrefixEpoch(2),
    };
    let pass = crate::run::concepts::prefix_match::factory::new(Off, tree.lookup().clone());
    check(&super::factory::new(Off, pass), frame);
}

fn check(service: &impl PrefixPatternWalkServicePort, frame: PatternEvalCtx<'_>) {
    let input = frame.input;
    let pattern = token_pattern();
    let token = &pattern.nodes[0];
    let program = token_dispatch();
    let mut cache = PrefixKindDispatch::default();
    // A different vocabulary must not reuse a compiled token posting.
    assert_eq!(
        service
            .resolve_pattern_dispatch(&program, &[99.into()], &mut cache)
            .node_codes,
        Box::from([])
    );
    assert_eq!(
        service
            .resolve_pattern_dispatch(&program, input.kind_words, &mut cache)
            .node_codes,
        Box::from([2.into()])
    );
    check_rebuilt_codes(service, &program, &mut cache);
    let dispatch = service.resolve_pattern_dispatch(&program, input.kind_words, &mut cache);
    assert!(std::ptr::eq(dispatch, &raw const program.pattern_dispatch));
    let mid = PrefixMatcherId(0);
    assert_eq!(
        service.pattern_node_codes(dispatch, mid, PrefixReg(0)),
        &[2.into()]
    );
    assert_eq!(service.pattern_node_codes(dispatch, mid, PrefixReg(1)), &[]);
    assert_eq!(
        service.pattern_node_codes(dispatch, PrefixMatcherId(1), PrefixReg(0)),
        &[]
    );
    let codes = service.pattern_node_codes(dispatch, mid, PrefixReg(0));
    let [root, left, right, first, last] = [0_u32, 1, 2, 3, 4].map(Position::from);
    assert_eq!(service.visible_positions(&frame, &[first, last]), &[first]);
    assert_eq!(service.count_codes_postings(&frame, codes), 1.into());
    assert_eq!(
        service.children(&frame, root).collect::<Vec<_>>(),
        [left, right]
    );
    assert_eq!(service.presence(&frame, 2.into()), Presence::Present);
    assert_eq!(service.check(&frame, token, first), EvalOutcome::Match);
    assert_eq!(
        service.pattern_proved_empty(&frame, &pattern, mid, dispatch, &[]),
        Presence::Absent
    );
    let hidden = PatternEvalCtx {
        limit: first,
        ..frame
    };
    assert_eq!(
        service.pattern_proved_empty(&hidden, &pattern, mid, dispatch, &[]),
        Presence::Present
    );
    let mut epochs = PrefixScratch::default().span_epochs;
    assert_eq!(
        service.validate_text_buckets(&frame, codes, &[], Presence::Absent, &mut epochs),
        WalkOutcome::Done
    );
    assert_eq!(
        service.validate_all_spans(&frame, &mut epochs),
        WalkOutcome::Done
    );
    let regs = [first; crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS];
    assert_eq!(
        service.eval_guards(
            &frame,
            &[PatternGuard::RegNe(PrefixReg(0), PrefixReg(1))],
            &[],
            &regs
        ),
        EvalOutcome::NoMatch
    );
    let mut stack = crate::prefix::types::PositionStack(vec![right]);
    let witness = ExistentialCheck {
        host: PrefixReg(0),
        polarity: CheckPolarity::Exists,
        host_cond: token.clone(),
        steps: Box::new([]),
    };
    assert_eq!(
        service.eval_existential_check(&frame, &witness, first, &mut stack),
        EvalOutcome::Match
    );
    assert_eq!(
        service
            .axis(
                &frame,
                left,
                AxisPatternDir::Child,
                token,
                ExistsMark::Unmarked,
                &mut stack
            )
            .collect::<Vec<_>>(),
        [Continue(first)]
    );
    assert_eq!(stack, [right]);
}

fn token_pattern() -> TreePattern {
    TreePattern {
        nodes: Box::from([NodeCheck {
            required_kinds: Box::from([LiteralWord(12)]),
            condition: PrefixCondition::Always,
            field: FieldCondition::default(),
            must_have_parent: Presence::Present,
            reads_base_text: Presence::Absent,
            needs_text: Presence::Absent,
            needs_span: Presence::Absent,
            seed: None,
        }]),
        axes: Box::new([]),
        guards: Box::new([]),
        checks: Box::new([]),
        child_counts: Box::new([]),
        anchors: Box::new([]),
        emit_regs: Box::from([PrefixReg(0)]),
        upstream_text_kinds: Box::new([]),
        upstream_text_fields: Box::new([]),
        rhs_text_kinds: Box::new([]),
        rhs_text_fields: Box::new([]),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
    }
}

fn check_rebuilt_codes(
    service: &impl PrefixPatternWalkServicePort,
    program: &SyntaxPrefixProgram,
    cache: &mut PrefixKindDispatch,
) {
    // The compiled fast path leaves the runtime cache intact. Moving the token
    // to index zero and removing it again both require resolving the matcher.
    assert_eq!(
        service
            .resolve_pattern_dispatch(program, &[99.into()], cache)
            .node_codes,
        Box::from([])
    );
    assert_eq!(
        service
            .resolve_pattern_dispatch(program, &[12.into(), 99.into()], cache)
            .node_codes,
        Box::from([0.into()])
    );
    assert_eq!(
        service
            .resolve_pattern_dispatch(program, &[99.into()], cache)
            .node_codes,
        Box::from([])
    );
}

fn token_dispatch() -> SyntaxPrefixProgram {
    SyntaxPrefixProgram {
        matchers: Box::from([PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::TreePattern(Box::new(token_pattern())),
        }]),
        kind_words_snapshot: Box::from([LiteralWord(10), LiteralWord(11), LiteralWord(12)]),
        pattern_dispatch: PatternKindDispatch {
            matcher_node_base: Box::from([PrefixDispatchOffset(0)]),
            node_offsets: Box::from([PrefixDispatchOffset(0), PrefixDispatchOffset(1)]),
            node_codes: Box::from([2.into()]),
            ..PatternKindDispatch::default()
        },
        ..SyntaxPrefixProgram::default()
    }
}
