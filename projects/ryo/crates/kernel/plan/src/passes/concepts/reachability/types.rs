//! Data types for multiplicity blindness and semijoin source analysis.

use ryo_operators::steps::types::SourceOrdinal;
use ryo_operators::steps::types::StepNumber;

/// Memoization state for graph reachability predicates over steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worked {
    /// Not yet evaluated.
    Open,
    /// Predicate holds.
    Holds,
    /// Predicate does not hold.
    Fails,
}

/// Operand role name for multiplicity checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InputRole {
    /// Primary `from` stream.
    From,
    /// `left` input of a binary operator.
    Left,
    /// `right` input of a binary operator.
    Right,
    /// Non-row-preserving or graph/metadata role.
    Other,
}

/// Whether a step processes each input row independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowBehavior {
    /// Each `from` row passes through independently.
    RowWise,
    /// Multi-row, set, or graph operator.
    Other,
}

/// Whether a `group-count` counts distinct non-empty values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Distinctness {
    /// Counts distinct non-empty column values.
    Distinct,
    /// Counts every row or not a `group-count`.
    AllRows,
}

/// Whether consumers of a step can observe duplicate rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiplicityView {
    /// No consumer can observe duplicate rows.
    Blind,
    /// At least one consumer can observe duplicate rows.
    Observing,
}

/// Whether `kept_source` requires a cross-source join condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinTestPolicy {
    /// Require at least one conjunct reading both aliases.
    Required,
    /// Allow unconditional two-source selects.
    Optional,
}

/// Which source of a two-source select supplies all projected columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptSource {
    /// Source at position 0.
    First,
    /// Source at position 1.
    Second,
}

/// Planned probe mark computed before mutating `Steps`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProbePatch {
    /// Step to mark.
    pub step: StepNumber,
    /// Source ordinal to probe.
    pub probed: SourceOrdinal,
}

/// Eligible probe patches collected before mutating `Steps`.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbePatches(pub Vec<ProbePatch>);
