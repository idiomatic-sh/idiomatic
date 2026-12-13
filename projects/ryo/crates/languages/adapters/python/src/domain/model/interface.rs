//! The `model` concept's interface: shared model table operations.

use super::types::{KeyTable, KeyTableState};
use ryo_language::Count;

/// Interface for managing shared semantic model tables.
pub(crate) trait Model: ResetKeyTable {
    /// Reserve space for additional staged words, invalidating the file on refusal.
    fn reserve_pending<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        additional: Count,
    ) -> KeyTableState;

    /// Discard every class after a failed key reservation.
    fn refuse_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>);

    /// Start a new reverse pass only if all positions and class slots can be represented.
    fn prepare_key_table<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        count: Count,
    ) -> KeyTableState;
}

/// The file walk only needs to release retained key-table entries.
pub(crate) trait ResetKeyTable {
    /// Clear a retained per-file key table for reuse on the next file.
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>);
}
