//! Replay keys identify recorded work across module moves. The capture's
//! component entry identifies the current source file independently.

/// Stable point for the recorded `build_text_and_tree_call` workload.
pub(crate) const POINT_BUILD_TEXT_AND_TREE_CALL: &str =
    "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call";
