//! Values exchanged with measurement adapters.

pub use super::outcome_name::value::OutcomeName;
pub use super::point_name::value::PointName;
pub use super::rows_in::value::RowsIn;
pub use super::rows_out::value::RowsOut;

/// The zero-sized start returned when measurement is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;
