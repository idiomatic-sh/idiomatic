//! Build the final grammar summary for a parser pass.
use crate::tree_read::types::{FileColumns, TokenDemand};
use ryo_table::table::types::Count;
/// Publish a vocabulary bitset from the finished posting offsets.
pub trait TreeWriteServicePort: Clone + Send + Sync + 'static {
    /// Set the projection contract on reset worker columns before the first parser event.
    fn begin(&self, columns: &mut FileColumns, demand: TokenDemand, source_length: Count);
    /// Update every populated kind, retaining the grammar's complete width.
    fn present(&self, columns: &mut FileColumns, kinds: Count);
}
