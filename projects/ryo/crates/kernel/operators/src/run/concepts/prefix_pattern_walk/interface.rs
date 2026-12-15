//! Resolve pattern dispatch against the current vocabulary.
use super::types::{PatternEvalCtx, WalkOutcome};
use crate::compare::types::LiteralWord;
use crate::operands::types::ExistsMark;
use crate::prefix::types::PrefixKindDispatch;
use crate::prefix::types::{MatcherFileState, SpanEpochs};
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::{
    AxisPatternDir, ChildCountSpec, ExistentialCheck, NodeCheck, PatternGuard, PrefixMatcherId,
    TreePattern,
};
use crate::prepare::concepts::prefix::types::{PatternKindDispatch, SyntaxPrefixProgram};
use crate::run::concepts::prefix_match::types::EvalOutcome;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::{KindBits, Presence};
use std::ops::ControlFlow;

/// Resolve reusable pattern indexes for active and deferred scans.
pub(crate) trait PrefixPatternWalkServicePort {
    /// Borrow the pre-resolved [`PatternKindDispatch`] matching `kind_words`, rebuilding worker cache if needed.
    fn resolve_pattern_dispatch<'a>(
        &self,
        program: &'a SyntaxPrefixProgram,
        kind_words: &[CellWord],
        cache: &'a mut PrefixKindDispatch,
    ) -> &'a PatternKindDispatch;
    /// Bind a traversal to one immutable file extent.
    fn walk<'a>(&'a self, frame: PatternEvalCtx<'a>) -> impl PatternCursorServicePort + 'a;
}
/// Traversal for the current extent. The cursor borrows the worker lookup.
pub(crate) trait PatternCursorServicePort {
    /// The active limits and borrowed file data.
    fn frame(&self) -> &PatternEvalCtx<'_>;
    /// Restrict sorted postings to the current file's visible tree positions.
    fn visible_positions<'a>(&self, positions: &'a [Position]) -> &'a [Position];
    /// Check a candidate against the active predicates.
    fn check(&self, node: &NodeCheck, at: Position) -> EvalOutcome;
    /// Check the current file's kind mask.
    fn presence(&self, kind: KindBits) -> Presence;
    /// Check whether any register of `pattern` is proved empty by an empty `seed` or absent kind.
    fn pattern_proved_empty(
        &self,
        pattern: &TreePattern,
        mid: PrefixMatcherId,
        pat_dispatch: &PatternKindDispatch,
        states: &[MatcherFileState],
    ) -> Presence;
    /// Validate spans for pre-resolved `kind_codes`, `text_fields`, and optional full-tree span flag.
    fn validate_text_buckets(
        &self,
        kind_codes: &[KindBits],
        text_fields: &[LiteralWord],
        all_spans: Presence,
        epochs: &mut SpanEpochs,
    ) -> WalkOutcome;
    /// Validate spans across every present `TextCarriage::Carries` kind once per file (cached in `epochs`).
    fn validate_all_spans(&self, epochs: &mut SpanEpochs) -> WalkOutcome;
    /// Count visible positions across a pre-resolved `KindBits` slice in O(codes.len()).
    fn count_codes_postings(&self, codes: &[KindBits]) -> Count;
    /// Evaluate all pairwise, ordinal, and child-count guards on the fully bound `regs`.
    fn eval_guards(
        &self,
        guards: &[PatternGuard],
        child_counts: &[ChildCountSpec],
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> EvalOutcome;
    /// Evaluate one `ExistentialCheck` rooted at `host_pos`.
    fn eval_existential_check(
        &self,
        check: &ExistentialCheck,
        host_pos: Position,
        desc_stack: &mut Vec<Position>,
    ) -> EvalOutcome;
    /// Yield matches in the original traversal order and stop at the first invalid span.
    fn axis<'a>(
        &'a self,
        start: Position,
        direction: AxisPatternDir,
        domain: &'a NodeCheck,
        exists: ExistsMark,
        desc_stack: &'a mut Vec<Position>,
    ) -> impl Iterator<Item = ControlFlow<WalkOutcome, Position>> + 'a;
    /// Iterate the direct children admitted by the current extent.
    fn children(&self, parent: Position) -> impl Iterator<Item = Position> + '_;
}
