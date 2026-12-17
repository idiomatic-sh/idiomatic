//! Stable measurement identities for worker coverage decisions.
use super::types::CompletenessPoint;
use instrumentation::PointName;
impl From<CompletenessPoint> for PointName {
    fn from(point: CompletenessPoint) -> Self {
        match point {
            CompletenessPoint::Sensitivity => {
                const { instrumentation::point_literal(super::constants::POINT_SENSITIVITY) }
            }
        }
    }
}
