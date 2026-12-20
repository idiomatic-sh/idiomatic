//! Typed measurement vocabulary for the declaration resolver.
use core::ops::{Deref, DerefMut};
use instrumentation::PointName;
use ryo_ryoql::check::types::NamedRelationSchema;

/// Ordered list of named relation schemas available when checking a query.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NamedDeclarations(pub Vec<NamedRelationSchema>);

impl Deref for NamedDeclarations {
    type Target = Vec<NamedRelationSchema>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for NamedDeclarations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<NamedRelationSchema>> for NamedDeclarations {
    fn from(value: Vec<NamedRelationSchema>) -> Self {
        Self(value)
    }
}

impl PartialEq<Vec<NamedRelationSchema>> for NamedDeclarations {
    fn eq(&self, other: &Vec<NamedRelationSchema>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[NamedRelationSchema; N]> for NamedDeclarations {
    fn eq(&self, other: &[NamedRelationSchema; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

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
                const { instrumentation::point_literal(super::constants::DECLARATIONS) }
            }
        }
    }
}
