//! Internal types for cut-boundary single-source selection pushdown.

use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;

/// Whether all written source aliases on an outer `Select` are pairwise distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AliasDistinctness {
    /// Every written source alias is distinct.
    Distinct,
    /// Two or more sources share the same written alias.
    Duplicate,
}

/// Whether every step's direct inputs strictly precede it in step order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepOrdering {
    /// All input references point strictly backward.
    Topological,
    /// At least one input reference points forward or to itself.
    NonTopological,
}

/// Newly built single-source pushed filter select and its admitted output shape.
pub(super) struct PushedFilter {
    /// Single-source select arguments executing the pushed conjuncts.
    pub call: SelectArguments,
    /// Output shape matching `call.columns`.
    pub shape: Shape,
}

/// Whether a select or scalar expression is guaranteed total (infallible) for cut pushdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CutPushdownTotality {
    /// Expression cannot fault at bind or evaluation time on any row.
    Total,
    /// Expression may fault or refuse dynamically and must not be reordered across the cut.
    Fallible,
}

/// Which source slot(s) of a multi-source select a conjunct references.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConjunctScope {
    /// References no source columns (pure constant).
    Constant,
    /// References columns from exactly one source slot.
    Single(Count),
    /// References columns from two or more distinct source slots.
    Multi,
    /// Contains a column reference that could not be resolved to an admitted source column.
    Unresolved,
}

/// Single-source conjuncts factored out for one source slot of a select.
#[derive(Debug)]
pub(super) struct SlotPushdown {
    /// Source slot ordinal in the outer `SelectArguments::sources`.
    pub slot: Count,
    /// Original file-local step before remapping.
    pub old_step: StepNumber,
    /// Single-source conjuncts already rewritten to the canonical pushed alias.
    pub predicates: Vec<PlanExpression>,
}

/// Complete pushdown plan computed for one cross-file multi-source `Select`.
#[derive(Debug)]
pub(super) struct SelectPushdownPlan {
    /// Per-slot filter pushes in ascending slot order.
    pub slots: Vec<SlotPushdown>,
    /// `PlanConjuncts` remaining in `SelectArguments::condition`.
    pub kept_cond: Vec<PlanExpression>,
    /// `PlanConjuncts` remaining in `ProbeMark::Filtered`, if the select carried one.
    pub kept_probe: Vec<PlanExpression>,
}

/// Canonical alias configuration passed while materializing pushed single-source filter selects.
pub(super) struct PushdownConfig {
    /// Canonical alias assigned to pushed single-source selects.
    pub canon_alias: SourceAlias,
}

/// Destinations for predicates moved to a source or retained on the outer select.
#[derive(Debug)]
pub(super) struct ConjunctPartition<'a> {
    /// Predicates eligible for pushdown, indexed by source slot.
    pub(super) pushed_by_slot: &'a mut [Vec<PlanExpression>],
    /// Predicates that still require evaluation on the outer select.
    pub(super) kept: &'a mut Vec<PlanExpression>,
}
