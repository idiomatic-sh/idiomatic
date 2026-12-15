//! Candidate positions for a syntax pattern anchor.
use crate::prepare::concepts::prefix::types::AnchorPlan;
use crate::prepare::concepts::prefix::types::BytePredicate;
use crate::run::concepts::prefix::types::PrefixHitOffset;
use crate::run::types::PrefixPassInput;
use ryo_table::table::types::Count;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::Presence;

/// Source of candidate positions for the chosen [`AnchorPlan`].
#[derive(Clone, Copy)]
pub(crate) enum AnchorSource {
    /// Anchor is statically or dynamically proved empty (0 candidates).
    Empty,
    /// Pre-filtered hit slice in `scratch.hit_positions[start..end]` from a fused `SingleNode` seed.
    SeedSlice(PrefixHitOffset, PrefixHitOffset),
    /// Direct CSR `tree.ids_of_kind` scan over the anchor's resolved `KindBits`.
    KindCodes,
}

/// Rarest anchor plan chosen for the open file alongside its candidate count and source.
pub(crate) struct AnchorChoice<'a> {
    /// Selected anchor plan.
    pub(crate) plan: &'a AnchorPlan,
    /// Candidate count for the selected anchor.
    pub(crate) count: Count,
    /// Where to read anchor candidate positions from.
    pub(crate) source: AnchorSource,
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
pub(crate) enum EvalOutcome {
    /// Element satisfied the predicate.
    Match,
    /// Element failed the predicate.
    NoMatch,
    /// Out-of-bounds span encountered; delegate this matcher to `RunService`.
    Fallback,
}

/// Result of counting matching direct children for a `ChildCountSpec`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChildCountOutcome {
    /// Counted every matching direct child cleanly.
    Count(Count),
    /// Invalid span encountered; delegate matcher to `RunService`.
    Fallback,
}

/// Bundled tree-extent context passed to child-count and pattern-guard evaluators.
pub(crate) struct GuardEvalCtx<'a> {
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
