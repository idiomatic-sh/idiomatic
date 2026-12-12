//! Typed measurement vocabulary for the judge port.

use instrumentation::{PointName, point_literal};

/// Production dispatch through the plan adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JudgePoint {
    /// Time one concrete adapter call.
    Plan,
}

impl From<JudgePoint> for PointName {
    fn from(point: JudgePoint) -> Self {
        match point {
            JudgePoint::Plan => const { point_literal(super::constants::PLAN) },
        }
    }
}
