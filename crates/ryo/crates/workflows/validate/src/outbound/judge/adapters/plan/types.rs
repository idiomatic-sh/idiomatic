//! Closed vocabulary of measuring points owned by the plan judge adapter.

use super::constants::POINT_JUDGE;
use instrumentation::{PointName, point_literal};

/// Measuring points recorded by [`super::adapter::JudgePlanAdapter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JudgePoint {
    /// `validate.validate.judge`: judging a checked query through `Lower::judge`.
    Judge,
}

impl From<JudgePoint> for PointName {
    fn from(point: JudgePoint) -> Self {
        match point {
            JudgePoint::Judge => const { point_literal(POINT_JUDGE) },
        }
    }
}
