//! Unit proofs for `run::concepts::prefix_pattern_walk::service` CSR traversal and span validation.
#![cfg(test)]

use super::interface::PrefixPatternWalkServicePort as _;
use super::types::{PatternEvalCtx, WalkOutcome};
use crate::compare::types::Comparator;
use crate::prepare::concepts::prefix::types::{PatternChildOrdinal, PatternGuard, PrefixReg};
use crate::run::concepts::prefix::types::{PrefixEpoch, PrefixScratch};
use crate::run::concepts::resources::types::OpenFileBytes;
use crate::run::types::{PrefixPassInput, TextCarriage};
use ryo_table::table::types::{CellWord, Count, Offset, Position};
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::{tree_events::interface::TreeEventsServicePort as _, tree_read::types::Presence};

#[test]
fn guards_and_all_spans_validation_respect_ordinals_and_invalid_spans() {
    let source = b"ab".to_vec();
    let mut tree = crate::builder::empty_tree();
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
    let pass =
        crate::run::concepts::prefix_match::factory::new(&instrumentation::Off, tree.lookup());
    let guard_ctx = super::factory::new(
        &pass,
        PatternEvalCtx {
            predicates: &[],
            input: &input,
            is_own: Presence::Present,
            limit: Position::from(3_u32),
            has_embedded: Presence::Absent,
            file_epoch: PrefixEpoch(1),
        },
    );
    assert_eq!(
        guard_ctx.eval_guards(&guards, &[], &regs),
        crate::run::concepts::prefix_match::types::EvalOutcome::Match
    );
    let restricted = super::factory::new(
        &pass,
        PatternEvalCtx {
            limit: Position::from(2_u32),
            has_embedded: Presence::Present,
            ..*guard_ctx.frame()
        },
    );
    assert_eq!(
        restricted.visible_positions(&regs[..2]),
        &[Position::from(1_u32)]
    );
    assert_eq!(guard_ctx.visible_positions(&regs[..2]), &regs[..2]);
    let ctx = super::factory::new(
        &pass,
        PatternEvalCtx {
            predicates: &[],
            input: &input,
            is_own: Presence::Present,
            limit: Position::from(3_u32),
            has_embedded: Presence::Absent,
            file_epoch: PrefixEpoch(1),
        },
    );
    let mut scratch = PrefixScratch {
        file_epoch: PrefixEpoch(1),
        ..PrefixScratch::default()
    };
    assert_eq!(
        ctx.validate_all_spans(&mut scratch.span_epochs),
        WalkOutcome::Fallback
    );
    assert_eq!(scratch.span_epochs.all_spans_invalid_own, PrefixEpoch(1));
}

#[test]
fn resolve_pattern_dispatch_rebuilds_on_changed_words_and_borrows_exact_matches() {
    use crate::compare::types::LiteralWord;
    use crate::prepare::concepts::prefix::types::{
        PatternKindDispatch, PrefixDispatchOffset, SyntaxPrefixProgram,
    };
    use crate::run::concepts::prefix::types::PrefixKindDispatch;
    let kit = instrumentation::recording::Recorder::default();
    let tree = crate::builder::empty_tree();
    let input = PrefixPassInput {
        tree: tree.as_ref(),
        source: OpenFileBytes::from([].as_slice()),
        kind_words: &[],
        field_words: &[],
        text_kinds: &[],
    };
    let pass = crate::run::concepts::prefix_match::factory::new(&kit, tree.lookup());
    let service = super::factory::new(
        &pass,
        PatternEvalCtx {
            predicates: &[],
            input: &input,
            is_own: Presence::Present,
            limit: 0.into(),
            has_embedded: Presence::Absent,
            file_epoch: PrefixEpoch(1),
        },
    );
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
    use crate::operands::types::ExistsMark;
    use crate::prepare::concepts::prefix::types::{AxisPatternDir, NodeCheck, PrefixCondition};
    use crate::prepare::concepts::prefix_fields::service::field_always;
    use std::ops::ControlFlow::Continue;
    let mut tree = crate::builder::empty_tree();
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
    let pass =
        crate::run::concepts::prefix_match::factory::new(&instrumentation::Off, tree.lookup());
    let walker = super::factory::new(
        &pass,
        PatternEvalCtx {
            predicates: &[],
            input: &input,
            is_own: Presence::Present,
            limit: Position::from(5_u32),
            has_embedded: Presence::Absent,
            file_epoch: PrefixEpoch(1),
        },
    );
    let domain = NodeCheck {
        required_kinds: Box::from([]),
        condition: PrefixCondition::Always,
        field: field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        needs_text: Presence::Absent,
        needs_span: Presence::Absent,
        seed: None,
    };
    // Node rows precede token rows in the finished tree.
    let [root, left, right, first, last] = [0_u32, 1, 2, 3, 4].map(Position::from);
    let mut stack = vec![left];
    assert_eq!(
        walker
            .axis(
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
        walker
            .axis(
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
        walker
            .axis(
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
        let mut partially_read = walker.axis(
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

/// Write two sibling nodes with one token each.
fn write_siblings(tree: &mut impl ryo_tree::tree_read::interface::TreeReadServicePort) {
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
    use crate::operands::types::ExistsMark;
    use crate::prepare::concepts::prefix::types::{AxisPatternDir, NodeCheck, PrefixCondition};
    use crate::prepare::concepts::prefix_fields::service::field_always;
    use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText};
    use std::ops::ControlFlow::Continue;
    let mut tree = crate::builder::empty_tree();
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
        field: field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        needs_text: Presence::Absent,
        needs_span: Presence::Absent,
        seed: None,
    };
    let children = |is_own, limit| {
        let pass =
            crate::run::concepts::prefix_match::factory::new(&instrumentation::Off, tree.lookup());
        let walker = super::factory::new(
            &pass,
            PatternEvalCtx {
                predicates: &[],
                input: &input,
                is_own,
                limit,
                has_embedded: Presence::Present,
                file_epoch: PrefixEpoch(1),
            },
        );
        walker
            .axis(
                0.into(),
                AxisPatternDir::Child,
                &domain,
                ExistsMark::Unmarked,
                &mut Vec::new(),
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
