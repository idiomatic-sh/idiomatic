//! Wire names observed at the stops boundary.
use crate::run::types::{OperatorsOutcome, OperatorsPoint};

/// Admission decision for one requested node.
pub(super) const STOP: OperatorsPoint = OperatorsPoint::Stop;

/// The node can be skipped on this file.
pub(super) const EMPTY: OperatorsOutcome = OperatorsOutcome::Empty;

/// The worker must continue with this node.
pub(super) const PROCEED: OperatorsOutcome = OperatorsOutcome::Proceed;
