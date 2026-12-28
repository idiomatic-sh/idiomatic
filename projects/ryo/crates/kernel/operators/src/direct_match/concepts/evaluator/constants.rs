//! Instrumentation point labels for `evaluator`.

/// Instrumentation point label for Phase-2 exclusion evaluation.
pub(super) const POINT_EXCLUSIONS: &str =
    "ryo_operators::direct_match::concepts::evaluator::service.exclusions";

/// Instrumentation point for creating the per-file evaluation stream.
pub(super) const POINT_BEGIN: &str =
    "ryo_operators::direct_match::concepts::evaluator::service.begin";
