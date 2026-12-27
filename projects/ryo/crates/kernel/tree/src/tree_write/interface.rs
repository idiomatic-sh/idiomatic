//! Build the final grammar summary for a parser pass.
use crate::tree_read::types::FileColumns;
use ryo_table::table::types::Count;
/// Publish a vocabulary bitset from the finished posting offsets.
pub trait TreeWriteServicePort: Clone + Send + Sync + 'static {
    /// Configure reset worker columns for a nodes-only visit with deferred tokens.
    fn begin_nodes_only(&self, columns: &mut FileColumns, source_length: Count);
    /// Configure reset worker columns for a full visit with materialized tokens.
    fn begin_with_tokens(&self, columns: &mut FileColumns, source_length: Count);
    /// Update every populated kind, retaining the grammar's complete width.
    fn present(&self, columns: &mut FileColumns, kinds: Count);
}
