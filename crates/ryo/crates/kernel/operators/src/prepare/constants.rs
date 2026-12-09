//! Wire names observed at the prepare boundary.
use crate::run::types::OperatorsPoint;
use instrumentation::{CountName, count_literal};

/// Binding a logical program.
pub(super) const PREPARE: OperatorsPoint = OperatorsPoint::Prepare;

/// Number of logical nodes presented for binding.
pub(super) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Number of bound nodes returned.
pub(super) const ROWS_OUT: CountName = count_literal(b"rows_out");
