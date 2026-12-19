//! Replay keys identify recorded work across module moves. The capture's
//! component entry identifies the current source file independently.

/// Stable point for the recorded `take_constant_rows` workload.
pub(crate) const POINT_TAKE_CONSTANT_ROWS: &str =
    "ryo_plan::expansion::concepts::parsers::service::take_constant_rows";
