//! Typed measurement vocabulary for the declaration resolver.

use instrumentation::{PointName, point_literal};

/// Language resolution timing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidationLanguagesPoint {
    /// Merge explicit and linked declarations.
    Declarations,
}

impl From<ValidationLanguagesPoint> for PointName {
    fn from(point: ValidationLanguagesPoint) -> Self {
        match point {
            ValidationLanguagesPoint::Declarations => {
                const { point_literal(super::constants::DECLARATIONS) }
            }
        }
    }
}
