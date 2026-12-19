//! Typed measurement vocabulary for the check port.
use instrumentation::PointName;

/// Production dispatch through the ryoql adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckPoint {
    /// Time one concrete adapter call.
    Ryoql,
}

impl From<CheckPoint> for PointName {
    fn from(point: CheckPoint) -> Self {
        match point {
            CheckPoint::Ryoql => const { instrumentation::point_literal(super::constants::RYOQL) },
        }
    }
}
