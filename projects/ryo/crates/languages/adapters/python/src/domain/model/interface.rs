//! The `model` concept's interface: shared model table operations.

use super::types::KeyTable;
use ryo_language::Count;

/// Interface for managing shared semantic model tables.
pub(crate) trait Model {
    /// Clears a retained per-file key table for reuse on the next file.
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>);

    /// Releases the interning index and pending scratch of `table` while keeping `classes` intact.
    fn release_key_index<Class, Word>(&self, table: &mut KeyTable<Class, Word>, soft_cap: Count);

    /// Empties `table` completely and releases oversized buffers back to their soft caps.
    fn release_key_table<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        class_cap: Count,
        pending_cap: Count,
    );
}
