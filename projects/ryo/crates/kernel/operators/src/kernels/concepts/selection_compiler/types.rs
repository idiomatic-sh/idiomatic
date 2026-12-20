//! Nominal projection list and deferred admission status for selection compilation.
use crate::compare::types::Scalar;
use crate::operator_catalog::errors::OperatorFault;

/// Bound output projection expressions for a selection step.
#[repr(transparent)]
#[derive(Debug, Default)]
pub(crate) struct BoundProjectionValues(pub(crate) Vec<Scalar>);

/// Whether predicate binding admitted the selection or deferred a compile-time fault.
#[derive(Debug)]
pub(crate) enum DeferredAdmission {
    /// Predicate binding succeeded with no deferred fault.
    Admitted,
    /// Predicate binding recorded a fault to surface if any row reaches the predicate.
    Deferred(Box<OperatorFault>),
}
