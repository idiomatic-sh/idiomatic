//! Wire names observed at the run boundary.
use instrumentation::{CountName, PointName, count_literal, point_literal};

/// Execution of a requested node.
pub(crate) const RUN: PointName = point_literal(b"operators.run");

/// Materialization of a supplied relation.
pub(crate) const FILL: PointName = point_literal(b"operators.fill");

/// Rows read by one kernel invocation.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Rows returned by a kernel or a provider.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");
