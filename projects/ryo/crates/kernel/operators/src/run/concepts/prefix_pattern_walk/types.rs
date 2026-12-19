//! Per-pattern inputs and outcomes for syntax traversal.
use crate::operands::types::ExistsMark;
use crate::prefix::types::PrefixEpoch;
use crate::prepare::concepts::prefix::types::BytePredicate;
use crate::prepare::concepts::prefix::types::{AxisPatternDir, NodeCheck};
use crate::run::types::PrefixPassInput;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::Presence;

/// Signal returned from recursive pattern/probe traversal when an invalid span forces fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkOutcome {
    /// Traversal completed normally without encountering any out-of-bounds spans.
    Done,
    /// Out-of-bounds span or overflow encountered; delegate this matcher to `RunService`.
    Fallback,
}

/// Result of testing whether a witness exists for an `ExistentialCheck`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ProbeOutcome {
    /// At least one witness satisfied the probe chain.
    Found,
    /// Zero witnesses satisfied the probe chain.
    NotFound,
    /// Invalid span encountered during probing; delegate matcher to `RunService`.
    Fallback,
}

/// Per-file immutable context shared across recursive pattern hops.
#[derive(Clone, Copy, Debug)]
pub struct PatternEvalCtx<'a> {
    /// Deduplicated byte predicates from the compiled prefix program.
    pub predicates: &'a [BytePredicate],
    /// Per-file syntax tree, raw UTF-8 source, kind/field vocabularies, and text carriage flags.
    pub input: &'a PrefixPassInput<'a>,
    /// Active extent scope (`Present` = `Own`, `Absent` = `Whole`).
    pub is_own: Presence,
    /// Exclusive upper bound on admitted element `Position`s (`own_end` or `element_count`).
    pub limit: Position,
    /// Whether the tree contains embedded segments past `own_end`.
    pub has_embedded: Presence,
    /// Active file epoch for `spans_valid` / `spans_invalid` caching.
    pub file_epoch: PrefixEpoch,
}

/// Relation and domain shared by all steps of a syntax axis.
#[derive(Clone, Copy)]
pub(super) struct AxisTarget<'a> {
    /// Authored direction.
    pub(super) direction: AxisPatternDir,
    /// Domain applied before accepting a relative.
    pub(super) domain: &'a NodeCheck,
    /// Stop after a single witness when marked.
    pub(super) exists: ExistsMark,
}

/// Active traversal state held by `PrefixPatternWalkService` while iterating one syntax axis.
pub(super) struct AxisState<'a, 'f, C, F> {
    /// Active file evaluation context.
    pub(super) frame: &'a PatternEvalCtx<'f>,
    /// Authored direction, domain check, and existence stop policy.
    pub(super) target: AxisTarget<'a>,
    /// Current node cursor for ancestor, parent, and sibling walks.
    pub(super) current: Position,
    /// Remaining ancestor hops before termination.
    pub(super) remaining: Count,
    /// Active child iterator for `Child` and `Descendant` walks.
    pub(super) children: Option<C>,
    /// Pending descendant pushed onto `stack` before advancing.
    pub(super) pending: Option<Position>,
    /// Whether this walk has stopped early.
    pub(super) done: Presence,
    /// Stack depth to restore when this walk drops.
    pub(super) base: Count,
    /// Reusable descendant stack shared across nested walks.
    pub(super) stack: &'a mut Vec<Position>,
    /// Constructor opening a child iterator for each popped descendant.
    pub(super) open_children: F,
}
