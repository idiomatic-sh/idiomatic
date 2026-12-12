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
use instrumentation::Off;
use ryo_table::{CellWord, Count, Offset, Position};
use ryo_tree::{FileTree, Presence, TreeWrite as _};

#[test]
fn guards_and_all_spans_validation_respect_ordinals_and_invalid_spans() {
    let source = b"ab".to_vec();
    let mut tree = FileTree::<Off>::default();
    let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.token(1_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(1));
    sink.token(
        1_u16.into(),
        0_u16.into(),
        Offset::from(1),
        Offset::from(99),
    );
    sink.leave_node(Offset::from(2));
    let _done = ryo_tree::tree_write::service::finished(&mut sink);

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
        tree: &tree,
        source: OpenFileBytes::from(source.as_slice()),
        kind_words: &kind_words,
        field_words: &[],
        text_kinds: &text_kinds,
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
