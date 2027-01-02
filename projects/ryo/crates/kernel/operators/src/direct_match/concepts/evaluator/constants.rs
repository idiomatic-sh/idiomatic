//! Instrumentation point labels and evaluator invariants.

/// Instrumentation point label for Phase-2 exclusion evaluation.
pub(super) const POINT_EXCLUSIONS: &str =
    "ryo_operators::direct_match::concepts::evaluator::service.exclusions";

/// Instrumentation point for creating the per-file evaluation stream.
pub(super) const POINT_BEGIN: &str =
    "ryo_operators::direct_match::concepts::evaluator::service.begin";

/// Inline stack capacity for compound `Scalar` operand reduction (zero heap alloc for depth <= 8).
pub(super) const INLINE_VALUES_CAP: usize = 8;

/// Empty UTF-8 string slice used for inline `CompactString` initialization.
pub(super) const EMPTY_STR: &str = "";

/// Sentinel value representing an empty linked chain inside `RowWorkBufs::fact_pool`.
pub(super) const FACT_HEAD_EMPTY_RAW: u32 = u32::MAX;
