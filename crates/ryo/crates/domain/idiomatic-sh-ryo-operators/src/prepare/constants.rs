//! Wire names observed at the prepare boundary.
use instrumentation::{CountName, PointName, count_literal, point_literal};

/// Binding a logical program.
pub(super) const PREPARE: PointName = point_literal(b"operators.prepare");

/// Number of logical nodes presented for binding.
pub(super) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Number of bound nodes returned.
pub(super) const ROWS_OUT: CountName = count_literal(b"rows_out");
