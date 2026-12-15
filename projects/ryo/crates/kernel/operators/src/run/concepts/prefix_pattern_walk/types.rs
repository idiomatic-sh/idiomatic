//! Per-pattern inputs and outcomes for syntax traversal.
use crate::prepare::concepts::prefix::types::BytePredicate;
use crate::run::concepts::prefix::types::PrefixEpoch;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::Presence;
/// Signal returned from recursive pattern/probe traversal when an invalid span forces fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WalkOutcome {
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
#[derive(Clone, Copy)]
pub(crate) struct PatternEvalCtx<'a> {
    /// Deduplicated byte predicates from the compiled prefix program.
    pub predicates: &'a [BytePredicate],
    /// Per-file syntax tree, raw UTF-8 source, kind/field vocabularies, and text carriage flags.
    pub input: &'a crate::run::types::PrefixPassInput<'a>,
    /// Active extent scope (`Present` = `Own`, `Absent` = `Whole`).
    pub is_own: Presence,
    /// Exclusive upper bound on admitted element `Position`s (`own_end` or `element_count`).
    pub limit: Position,
    /// Whether the tree contains embedded segments past `own_end`.
    pub has_embedded: Presence,
    /// Active file epoch for `spans_valid` / `spans_invalid` caching.
    pub file_epoch: PrefixEpoch,
}

/// A relation requested by an axis hop or existential probe.
pub(super) struct AxisRequest<'a> {
    /// Origin of the traversal.
    pub start: Position,
    /// Relation between origin and candidate.
    pub direction: crate::prepare::concepts::prefix::types::AxisPatternDir,
    /// Domain filter for intermediate candidates.
    pub domain: &'a crate::prepare::concepts::prefix::types::NodeCheck,
    /// Whether the first candidate is sufficient.
    pub exists: crate::operands::types::ExistsMark,
}
