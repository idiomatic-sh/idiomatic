//! Map packed columns into the receiving worker.

use super::types::PackedTable;
use ryo_table::{FileRenumbering, WordRenumbering};

/// Map packed columns into the receiving worker.
pub(crate) trait Receive {
    /// Apply file and word maps while receiving a packed block.
    fn receive(
        &self,
        packed: &PackedTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> PackedTable;
}
