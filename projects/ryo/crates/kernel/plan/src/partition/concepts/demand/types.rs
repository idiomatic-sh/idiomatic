//! Data types for crossing demand proofs.

use crate::partition::types::NodeDemand;
use ryo_table::table::schema::ColumnNumber;

/// Keyed node demand proved for a crossing step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyedDemand {
    /// Source column carrying the demanded node key.
    pub column: ColumnNumber,
    /// Over-approximation of demanded node values.
    pub nodes: NodeDemand,
}

/// Whether a select or scalar expression cannot fail dynamically on any row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DemandTotality {
    /// Cannot fail dynamically on a row.
    Total,
    /// May fail or refuse dynamically on a row.
    Partial,
}
