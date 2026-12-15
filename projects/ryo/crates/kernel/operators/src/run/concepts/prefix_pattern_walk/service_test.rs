//! Unit proofs for `run::concepts::prefix_pattern_walk::service` CSR traversal and span validation.
#![cfg(test)]

use super::service::{
    PatternEvalCtx, WalkOutcome, eval_guards, slice_for_extent, validate_all_spans,
};
use crate::compare::types::Comparator;
use crate::prepare::concepts::prefix::types::{PatternChildOrdinal, PatternGuard, PrefixReg};
use crate::run::concepts::prefix::types::{PrefixEpoch, PrefixScratch};
use crate::run::concepts::resources::types::OpenFileBytes;
use crate::run::types::{PrefixPassInput, TextCarriage};
use ryo_table::table::types::{CellWord, Count, Offset, Position};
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
    let input = crate::run::concepts::prefix::service::Scan {
        reader: tree.lookup(),
        file: &input,
    };
    let guard_ctx = PatternEvalCtx {
        predicates: &[],
        input: &input,
        is_own: Presence::Present,
        limit: Position::from(3_u32),
        has_embedded: Presence::Absent,
        file_epoch: PrefixEpoch(1),
    };
    assert_eq!(
        eval_guards(&guard_ctx, &guards, &[], &regs),
        crate::run::concepts::prefix_match::service::EvalOutcome::Match
    );
    assert_eq!(
        slice_for_extent(
            &regs[..2],
            Presence::Present,
            Position::from(2_u32),
            Presence::Present
        ),
        &[Position::from(1_u32)]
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
        validate_all_spans(&ctx, &mut scratch),
        WalkOutcome::Fallback
    );
    assert_eq!(scratch.all_spans_invalid_own, PrefixEpoch(1));
}

#[test]
fn resolve_pattern_dispatch_rebuilds_on_changed_words_and_borrows_exact_matches() {
    use super::interface::PatternDispatch as _;
    use crate::compare::types::LiteralWord;
    use crate::prepare::concepts::prefix::types::{
        PatternKindDispatch, PrefixDispatchOffset, SyntaxPrefixProgram,
    };
    use crate::run::concepts::prefix::types::PrefixKindDispatch;
    let kit = instrumentation::recording::Recorder::default();
    let service = crate::StopsService::new(crate::FunctionItems::all(), kit.clone());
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

use ryo_tree::tree_read::interface::TreeReadServicePort as _;
