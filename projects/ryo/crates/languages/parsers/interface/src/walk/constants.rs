//! Internal instrumentation point names for flat preorder traversal.

/// Instrumentation point name for [`super::service::WalkService`] unvalidated preorder walks.
pub(super) const WALK_POINT: &str = "ryo_parser::walk::service::WalkService.walk";

/// Instrumentation point name for [`super::service::WalkService`] validated preorder walks.
pub(super) const WALK_VALIDATED_POINT: &str =
    "ryo_parser::walk::service::WalkService.walk_validated";
