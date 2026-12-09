//! Wire names observed at the stops boundary.
use crate::run::types::OperatorsPoint;
use instrumentation::{OutcomeName, outcome_literal};

/// Admission decision for one requested node.
pub(super) const STOP: OperatorsPoint = OperatorsPoint::Stop;

/// The node can be skipped on this file.
pub(super) const EMPTY: OutcomeName = outcome_literal(b"Empty");

/// The worker must continue with this node.
pub(super) const PROCEED: OutcomeName = outcome_literal(b"Proceed");
