//! Wire names observed at the prepare boundary.
use crate::run::types::{OperatorsCount, OperatorsPoint};

/// Binding a logical program.
pub(super) const PREPARE: OperatorsPoint = OperatorsPoint::Prepare;

/// Number of logical nodes presented for binding.
pub(super) const ROWS_IN: OperatorsCount = OperatorsCount::RowsIn;

/// Number of bound nodes returned.
pub(super) const ROWS_OUT: OperatorsCount = OperatorsCount::RowsOut;
