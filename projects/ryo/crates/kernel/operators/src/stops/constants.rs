//! Wire names observed at the stops boundary.
use crate::run::types::{OperatorsOutcome, OperatorsPoint};

/// Selection of the policies shared across files.
pub(super) const POLICY: OperatorsPoint = OperatorsPoint::StopPolicy;

/// Binding of a file to its configured policy.
pub(super) const BIND: OperatorsPoint = OperatorsPoint::StopBinding;

/// Admission decision for one requested node.
pub(super) const STOP: OperatorsPoint = OperatorsPoint::Stop;

/// The node can be skipped on this file.
pub(super) const EMPTY: OperatorsOutcome = OperatorsOutcome::Empty;

/// The worker must continue with this node.
pub(super) const PROCEED: OperatorsOutcome = OperatorsOutcome::Proceed;
