//! Measured `tree_text` operations.
use crate::tree_read::types::FileColumns;
use crate::tree_read::types::{PropertyId, PropertyText};
use ryo_table::table::types::Position;
/// Per-worker `tree_text` operations on the parser columns.
pub trait TreeTextServicePort: Clone + Send + Sync + 'static {
    /// Look up the recorded property while borrowing the source spelling.
    fn property_of<'a>(
        &self,
        columns: &'a FileColumns,
        at: Position,
        property: PropertyId,
    ) -> PropertyText<'a>;
}
