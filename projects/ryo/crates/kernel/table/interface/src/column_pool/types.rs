//! Column batches shared with the selected pool.
use crate::table::types::CellWord;

/// Cleared or filled columns transferred without copying.
#[derive(Debug, PartialEq, Eq)]
pub struct PoolColumns(pub Vec<Vec<CellWord>>);

impl PoolColumns {
    /// Create an empty pool column batch.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}
