//! Column batches shared with the selected pool.
use crate::table::types::CellWord;

/// Cleared or filled columns transferred without copying.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PoolColumns(pub Vec<Vec<CellWord>>);
