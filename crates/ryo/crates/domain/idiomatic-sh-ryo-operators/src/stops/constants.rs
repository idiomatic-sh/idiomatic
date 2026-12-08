//! Wire names observed at the stops boundary.
use instrumentation::{OutcomeName, PointName, outcome_literal, point_literal};

/// Admission decision for one requested node.
pub(super) const STOP: PointName = point_literal(b"operators.stop");

/// The node can be skipped on this file.
pub(super) const EMPTY: OutcomeName = outcome_literal(b"Empty");

/// The worker must continue with this node.
pub(super) const PROCEED: OutcomeName = outcome_literal(b"Proceed");
