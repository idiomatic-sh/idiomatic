//! Syntax anchor choices and observations from the current file.
use crate::compare::types::{Comparator, LiteralWord, PredicateOutcome};
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixHitOffset;
use crate::prefix::types::{MatcherFileState, PrefixEpoch};
use crate::prepare::concepts::prefix::types::AnchorPlan;
use crate::prepare::concepts::prefix::types::BytePredicate;
use crate::prepare::concepts::prefix::types::{
    FieldCondition, NodeCheck, PatternChildOrdinal, PrefixCondition,
};
use crate::run::types::PrefixPassInput;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::FieldCode;
use ryo_tree::tree_read::types::Presence;

/// Source of candidate positions for the chosen [`AnchorPlan`].
#[derive(Clone, Copy, Debug)]
pub enum AnchorSource {
    /// Anchor is statically or dynamically proved empty (0 candidates).
    Empty,
    /// Pre-filtered hit slice in `scratch.hit_positions[start..end]` from a fused `SingleNode` seed.
    SeedSlice(PrefixHitOffset, PrefixHitOffset),
    /// Direct CSR `tree.ids_of_kind` scan over the anchor's resolved `KindBits`.
    KindCodes,
}

/// Rarest anchor plan chosen for the open file alongside its candidate count and source.
#[derive(Debug)]
pub struct AnchorChoice<'a> {
    /// Selected anchor plan.
    pub plan: &'a AnchorPlan,
    /// Candidate count for the selected anchor.
    pub count: Count,
    /// Where to read anchor candidate positions from.
    pub source: AnchorSource,
}

/// Observed state of an optional fused `SingleNode` seed matcher for the active extent.
#[derive(Clone, Copy)]
pub(crate) enum SeedStatus {
    /// Seed unavailable, unevaluated, mismatched extent, or fell back.
    Unavailable,
    /// Seed ran cleanly on the matching extent and produced zero hits.
    Empty,
    /// Seed ran cleanly on the matching extent with hits in `hit_positions[start..end]`.
    Hits(PrefixHitOffset, PrefixHitOffset),
}

/// Outcome of evaluating a `PrefixCondition` against one tree element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvalOutcome {
    /// Element satisfied the predicate.
    Match,
    /// Element failed the predicate.
    NoMatch,
    /// Out-of-bounds span encountered; delegate this matcher to `RunService`.
    Fallback,
}

/// Result of counting matching direct children for a `ChildCountSpec`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildCountOutcome {
    /// Counted every matching direct child cleanly.
    Count(Count),
    /// Invalid span encountered; delegate matcher to `RunService`.
    Fallback,
}

/// Bundled tree-extent context passed to child-count and pattern-guard evaluators.
#[derive(Debug)]
pub struct GuardEvalCtx<'a> {
    /// Compiled byte predicates shared across the program.
    pub predicates: &'a [BytePredicate],
    /// Current file tree, source bytes, and kind-word tables.
    pub input: &'a PrefixPassInput<'a>,
    /// Whether the walk extent is restricted to the host file's own nodes.
    pub is_own: Presence,
    /// Upper position bound for visible tree nodes.
    pub limit: Position,
    /// Whether the file tree carries embedded subtrees.
    pub has_embedded: Presence,
}

/// Decoded raw source byte slice for `SourceMatches` span inspection.
#[derive(Clone, Copy)]
pub(crate) enum SpanBytes<'a> {
    /// Valid `&source[start..end]` slice.
    Slice(TextBytes<'a>),
    /// `ryo_table::table::types::ByteSpan::NO_SPAN` sentinel skipped without faulting by `SourceMatches`.
    NoSpan,
    /// Out-of-bounds span that faults with `InvalidSourceMatchSpan`.
    Invalid,
}

/// Crate-internal wrapper for an [`EvalOutcome`] built from [`ConditionInput`].
pub(crate) struct ConditionOutcome(pub(crate) EvalOutcome);

/// All precomputed values needed by a single condition on a syntax element.
pub(crate) struct ConditionInput<'a> {
    /// Compiled condition on this element.
    pub(crate) cond: &'a PrefixCondition,
    /// Shared byte predicates of the program.
    pub(crate) predicates: &'a [BytePredicate],
    /// Dictionary entry for the current kind.
    pub(crate) kind_word: LiteralWord,
    /// Shared text lookup, including the reason it failed.
    pub(crate) text: &'a Result<TextBytes<'a>, OperatorFault>,
    /// Span observed independently of the decoded text.
    pub(crate) span: SpanBytes<'a>,
}

/// A field constraint, its code, and the current file's dictionary mapping.
pub(crate) struct FieldTest<'a>(
    pub(crate) &'a FieldCondition,
    pub(crate) FieldCode,
    pub(crate) &'a [CellWord],
);

/// A child ordinal comparison in authored operand order.
pub(crate) struct OrdinalTest(
    pub(crate) PatternChildOrdinal,
    pub(crate) PatternChildOrdinal,
    pub(crate) Comparator,
);

/// Compiled predicate paired with bytes from the current syntax element.
pub(crate) struct ByteTest<'a>(pub(crate) &'a BytePredicate, pub(crate) TextBytes<'a>);

/// Crate-internal wrapper for a [`PredicateOutcome`] built from [`ByteTest`].
pub(crate) struct ByteOutcome(pub(crate) PredicateOutcome);

/// A node's fused seed is usable only within its original file epoch and extent.
pub(crate) struct SeedLookup<'a> {
    /// Pattern node that may have a fused seed.
    pub(crate) node: &'a NodeCheck,
    /// Active file's matcher states.
    pub(crate) states: &'a [MatcherFileState],
    /// Epoch owning those states.
    pub(crate) file_epoch: PrefixEpoch,
    /// Whether the node must belong to this file.
    pub(crate) is_own: Presence,
}
