//! Private worker-transfer numbering contract resolving source file and word identities.

use ryo_table::table::{errors::TableError, types::CellWord};

/// The worker's numbering for one source in the current destination.
pub(crate) trait CarryNumbers {
    /// Resolve the source path in the transfer world, reusing its id or assigning one on first use.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source file cannot be resolved.
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError>;

    /// Resolve the source spelling or reserved absent id in the destination; propagate either word refusal.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source word cannot be resolved.
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError>;
}
