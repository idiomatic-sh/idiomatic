//! Static instrumentation point names for `FlatTreeValidatorService`.

/// Inline ancestor stack capacity validated on the stack with zero heap allocations.
pub(super) const INLINE_STACK_CAPACITY: usize = 64_usize;
/// Instrumentation point recorded around `FlatTreeValidatorService::validate_flat_tree`.
pub(super) const VALIDATE_TREE_POINT: &str =
    "ryo_operators::flat_tree_validator::service::FlatTreeValidatorService.validate_flat_tree";
/// Instrumentation point recorded around `FlatTreeValidatorService::validate_monotonic_spans`.
pub(super) const VALIDATE_SPANS_POINT: &str =
    "ryo_operators::flat_tree_validator::service::FlatTreeValidatorService.validate_monotonic_spans";
