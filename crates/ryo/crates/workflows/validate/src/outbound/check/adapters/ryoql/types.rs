//! Closed vocabulary of measuring points owned by the RyoQL check adapter.

use super::constants::{POINT_CHECK, POINT_LOCATE, POINT_SUMMARY};
use instrumentation::{PointName, point_literal};

/// Measuring points recorded by [`super::adapter::CheckRyoqlAdapter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CheckPoint {
    /// `validate.validate.check`: front checking one query.
    Check,
    /// `validate.validate.locate`: locating an unknown kind comparison.
    Locate,
    /// `validate.validate.summary`: collecting relations and operators after judge succeeds.
    Summary,
}

impl From<CheckPoint> for PointName {
    fn from(point: CheckPoint) -> Self {
        match point {
            CheckPoint::Check => const { point_literal(POINT_CHECK) },
            CheckPoint::Locate => const { point_literal(POINT_LOCATE) },
            CheckPoint::Summary => const { point_literal(POINT_SUMMARY) },
        }
    }
}
