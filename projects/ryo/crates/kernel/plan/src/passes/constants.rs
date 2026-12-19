//! Column spellings owned by the marking passes.

/// Output column written by an axis step for each discovered relative.
pub(crate) const RELATED_COLUMN: &str = "related";

/// Head tag marking a legacy `["col", name, alias]` constant list.
pub(crate) const LEGACY_COL_TAG: &str = "col";

/// Keep the recorded filter pushdown point stable across the concept rename.
pub(crate) const POINT_MARK_PUSHDOWNS: &str =
    "ryo_plan::passes::concepts::expressions::service::mark_pushdowns";
