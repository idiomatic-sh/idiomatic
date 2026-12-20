//! Selection compilation target, bound projections and admission status.
use crate::compare::types::Scalar;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;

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

/// Program and node being bound into a compiled selection.
#[derive(Clone, Copy)]
pub(crate) struct SelectionTarget<'a> {
    /// Prepared graph containing `node`.
    pub program: &'a PreparedProgram,
    /// Node ordinal whose selection is being bound.
    pub node: PlanNodeId,
}
