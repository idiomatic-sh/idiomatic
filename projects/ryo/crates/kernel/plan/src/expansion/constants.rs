//! Operator and argument spellings read during plan expansion.

/// Refusal label when a `not(...)` filter carries no inner condition.
pub(crate) const MISSING_NEGATED_CONDITION: &str = "a negated condition";
/// Refusal label when an `any(...)` filter carries no alternative branch.
pub(crate) const MISSING_ALTERNATIVE: &str = "an alternative";

/// Join alias assigned to the left source of a lowered `join(...)` call.
pub(crate) const JOIN_LEFT_ALIAS: &str = "l";
/// Join alias assigned to the right source of a lowered `join(...)` call.
pub(crate) const JOIN_RIGHT_ALIAS: &str = "r";

/// Bare words treated as literal text constants when written without a source alias in a filter.
pub(crate) const TRUTH_WORDS: &[&str] = &["true", "false"];

/// Stable point for the recorded `lower_select_condition` workload.
pub(crate) const POINT_LOWER_SELECT_CONDITION: &str =
    "ryo_plan::expansion::concepts::filters::service::lower_select_condition";

/// Keep the recorded fragment binding point stable across the concept rename.
pub(crate) const POINT_BUILD_FRAGMENT_SCOPE: &str =
    "ryo_plan::expansion::concepts::statements::service::build_fragment_scope";

/// One past every possible vector index. Step zero is a valid predecessor.
pub(crate) const UNMAPPED_STEP: usize = usize::MAX;
