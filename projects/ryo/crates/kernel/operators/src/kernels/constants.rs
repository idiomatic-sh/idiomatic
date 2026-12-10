//! Externally observed measurement points for kernel binding and execution.
use crate::run::types::OperatorsPoint;

/// Measure a select while it probes a partner.
pub(crate) const SELECT_BAND: OperatorsPoint = OperatorsPoint::Band;

/// Measure construction of the reachable graph for a seeded join.
pub(crate) const ADJACENCY: OperatorsPoint = OperatorsPoint::Adjacency;

/// Measure the keyed partner of an antijoin.
pub(crate) const ANTI_PROBE: OperatorsPoint = OperatorsPoint::Probe;

/// Measure the render call requested by a row operation.
pub(crate) const RENDER: OperatorsPoint = OperatorsPoint::Render;
