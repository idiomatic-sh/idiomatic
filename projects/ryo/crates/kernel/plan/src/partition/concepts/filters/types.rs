//! Result of the filters analysis.

use crate::partition::types::CrossingKey;
use ryo_operators::prepare::types::ColumnSet;

/// Data and literal filters shared by the readers of one crossing.
#[derive(Debug, PartialEq, Eq)]
pub struct CrossingProjection {
    /// Columns to retain in the per-file output.
    pub columns: ColumnSet,
    /// Literal equalities that can restrict the transferred rows.
    pub keys: Vec<CrossingKey>,
}
