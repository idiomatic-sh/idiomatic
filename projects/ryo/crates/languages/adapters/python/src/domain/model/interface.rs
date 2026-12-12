//! The `model` concept's interface: shared model table operations.

use super::types::{KeyTable, KeyTableState};
use ryo_language::Count;

/// Interface for managing shared semantic model tables.
pub(crate) trait Model {
    /// Reserve space for additional staged words, invalidating the file on refusal.
    fn reserve_pending<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        additional: Count,
    ) -> KeyTableState;

    /// Bind the worker kit once at the start of a table build.
    fn preparer<'i, I>(&self, instruments: &'i I) -> Self::Preparer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Worker responsible for preflighting a whole class table.
    type Preparer<'i, I: ryo_language::Instruments + 'i>: PrepareKeyTable;

    /// Discard every class after a failed key reservation.
    fn refuse_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>);

    /// Clears a retained per-file key table for reuse on the next file.
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>);
}

/// Prepare a complete key index before traversal starts.
pub(crate) trait PrepareKeyTable {
    /// Start a new reverse pass only if all positions and class slots can be represented.
    fn prepare_key_table<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        count: Count,
    ) -> KeyTableState;
}
