//! Nominal projection list and deferred admission status for selection compilation.
use crate::compare::types::Scalar;
use crate::operator_catalog::errors::OperatorFault;

/// Bound output projection expressions for a selection step.
#[repr(transparent)]
#[derive(Debug, Default)]
pub(crate) struct BoundProjectionValues(pub(crate) Vec<Scalar>);

impl core::ops::Deref for BoundProjectionValues {
    type Target = Vec<Scalar>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for BoundProjectionValues {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<Scalar>> for BoundProjectionValues {
    fn from(value: Vec<Scalar>) -> Self {
        Self(value)
    }
}

impl From<BoundProjectionValues> for Vec<Scalar> {
    fn from(value: BoundProjectionValues) -> Self {
        value.0
    }
}

/// Whether predicate binding admitted the selection or deferred a compile-time fault.
#[derive(Debug)]
pub(crate) enum DeferredAdmission {
    /// Predicate binding succeeded with no deferred fault.
    Admitted,
    /// Predicate binding recorded a fault to surface if any row reaches the predicate.
    Deferred(Box<OperatorFault>),
}
