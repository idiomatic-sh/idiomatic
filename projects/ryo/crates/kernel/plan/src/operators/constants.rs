//! Replay keys identify recorded work across module moves. The capture's
//! component entry identifies the current source file independently.

/// Stable point for the recorded `build_operator_call` workload.
pub(crate) const POINT_BUILD_OPERATOR_CALL: &str =
    "ryo_plan::expansion::concepts::operators::service::build_operator_call";
