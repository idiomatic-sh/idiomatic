//! Internal instrumentation point names for flat-tree validation operations.

/// Instrumentation point name for [`super::service::TreeService`] flat-tree validation.
pub(super) const VALIDATE_FLAT_TREE_POINT: &str =
    "ryo_parser::tree::service::TreeService.validate_flat_tree";

/// Instrumentation point name for [`super::service::TreeService`] monotonic auxiliary-span validation.
pub(super) const VALIDATE_MONOTONIC_SPANS_POINT: &str =
    "ryo_parser::tree::service::TreeService.validate_monotonic_spans";

/// Instrumentation point name for [`super::service::TreeService`] validated tree construction.
pub(super) const VALIDATE_TREE_POINT: &str = "ryo_parser::tree::service::TreeService.validate_tree";

/// Instrumentation point name for [`super::service::TreeService`] builder finalization.
pub(super) const FINISH_BUILDER_POINT: &str =
    "ryo_parser::tree::service::TreeService.finish_builder";
