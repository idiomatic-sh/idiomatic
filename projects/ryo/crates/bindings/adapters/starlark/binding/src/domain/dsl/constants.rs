//! Pure query-DSL construction budgets and diagnostic messages.

use super::concepts::ir_handle::types::{AppliedPred, SelectorStep};
use ryo::query::select::{
    Arm, Cond, CountSelector, CrossSelector, EmitValue, KeyPair, MatchKeySide, Selector,
};

/// Maximum selector, expression, or series nesting depth permitted during construction.
pub(crate) const MAX_LOWER_DEPTH: usize = 64_usize;
/// Maximum total AST, condition, field, or expression nodes permitted in one query.
pub(crate) const MAX_LOWER_NODES: usize = 4_096_usize;
/// Maximum total clause-level conditions permitted across all arms of one query.
pub(crate) const MAX_LOWER_CONDS: usize = 4_096_usize;
/// Maximum total extra payload fields permitted across all arms of one query.
pub(crate) const MAX_LOWER_FIELDS: usize = 4_096_usize;
/// Truthful inline materialized overhead per canonical `Selector` (`size_of::<Selector>()`).
pub(crate) const MATERIALIZED_SELECTOR_OVERHEAD: usize = size_of::<Selector>();
/// Truthful inline materialized overhead per canonical `CountSelector` wrapper.
pub(crate) const MATERIALIZED_COUNT_OVERHEAD: usize = size_of::<CountSelector>();
/// Truthful inline materialized overhead per canonical `CrossSelector` wrapper.
pub(crate) const MATERIALIZED_CROSS_OVERHEAD: usize = size_of::<CrossSelector>();
/// Conservative materialized byte footprint per `StepNode` slot inside `Selector`'s arena vector.
pub(crate) const MATERIALIZED_NODE_BYTES: usize = 256_usize;
/// Conservative materialized byte footprint per `ArenaEdge` slot inside `Selector`'s edge vector.
pub(crate) const MATERIALIZED_EDGE_BYTES: usize = 256_usize;
/// Truthful materialized byte footprint per condition slot inside `Vec<FactCondition>`.
pub(crate) const MATERIALIZED_COND_BYTES: usize = size_of::<Cond>();
/// Truthful materialized byte footprint per payload field slot inside `Vec<EmitField>`.
pub(crate) const MATERIALIZED_FIELD_BYTES: usize = size_of::<Box<str>>() + size_of::<EmitValue>();
/// Truthful materialized byte footprint per join key pair inside `MatchKey::Many(Vec<KeyPair>)`.
pub(crate) const MATERIALIZED_KEY_PAIR_BYTES: usize = size_of::<KeyPair>();
/// Truthful materialized byte footprint per grouping key inside `CountSelector::keys`.
pub(crate) const MATERIALIZED_MATCH_KEY_SIDE_BYTES: usize = size_of::<MatchKeySide>();
/// Truthful backing-vector slot overhead per arm inside `Query::all` / `unless` arm lists.
pub(crate) const MATERIALIZED_ARM_SLOT_BYTES: usize = size_of::<Arm>();
/// Truthful slot size for one compiled inline predicate inside `Vec<AppliedPred>`.
pub(crate) const APPLIED_PRED_BYTES: usize = size_of::<AppliedPred>();
/// Truthful `Arc<SelectorStep>` heap allocation size (`size_of::<SelectorStep>()` + strong/weak refcounts).
pub(crate) const STEP_HANDLE_BYTES: usize =
    size_of::<SelectorStep>() + 2_usize * size_of::<usize>();
/// Maximum native Rust byte budget used by isolated DSL unit tests (32 MiB).
#[cfg(test)]
pub(crate) const MAX_DSL_NATIVE_BYTES: usize = 32_usize * 1024_usize * 1024_usize;

/// Diagnostic when a selector or expression exceeds the nesting depth cap.
pub(crate) const ERR_LOWER_DEPTH: &str = "query exceeds maximum nesting depth budget";
/// Diagnostic when a selector or expression exceeds the total node cap.
pub(crate) const ERR_LOWER_NODES: &str = "query exceeds maximum node budget";
/// Diagnostic when a non-prev/next branch is attached to a line anchor.
pub(crate) const ERR_LINE_BRANCH_AXIS: &str =
    "line anchors accept only prev(...) and next(...) branches";
/// Diagnostic when `QUERY` does not hold a native query builder value.
pub(crate) const ERR_EXPECTED_QUERY_VALUE: &str =
    "`QUERY` export must be constructed with query(...)";
/// Diagnostic when invoking a non-callable native DSL value.
pub(crate) const ERR_NOT_CALLABLE: &str = "this ryo value is not callable";
/// Diagnostic when materializing a query or cross-file selector would exceed the native byte budget.
pub(crate) const ERR_NATIVE_BUDGET: &str =
    "query materialization exceeded native allocation budget";
