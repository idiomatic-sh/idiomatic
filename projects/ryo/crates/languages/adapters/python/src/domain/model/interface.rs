//! The `model` concept's interface: shared model table operations.

use super::types::KeyTable;

/// Interface for managing shared semantic model tables.
pub(crate) trait Model {
    /// Discard every class after a failed key reservation.
    fn refuse_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>);

    /// Clears a retained per-file key table for reuse on the next file.
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>);
}
