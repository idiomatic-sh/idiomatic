//! Build the final grammar summary for a parser pass.
use crate::tree_read::types::FileColumns;
use ryo_table::table::types::Count;
/// Publish a vocabulary bitset from the finished posting offsets.
pub trait TreeWriteServicePort: Clone + Send + Sync + 'static {
    /// Update every populated kind, retaining the grammar's complete width.
    fn present(&self, columns: &mut FileColumns, kinds: Count);
}
