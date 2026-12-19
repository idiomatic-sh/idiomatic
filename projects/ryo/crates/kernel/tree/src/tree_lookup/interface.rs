//! Indexed and textual access to a published syntax file.
use crate::tree_read::types::{
    ElementForm, FileColumns, KindBits, KindsPresent, Presence, PropertyId, PropertyText, TokenText,
};
use ryo_table::row_lookup::types::ColumnIndex;
use ryo_table::table::types::{Offset, Position};
/// Operations on passive file data, bound to the worker’s indexes and measurement kit.
pub trait TreeLookupServicePort: Clone + Send + Sync + 'static {
    /// Receive detached postings for reuse after the tree has invalidated all derived data.
    fn recycle(&mut self, index: ColumnIndex);
    /// Release retained posting buffers after an oversized file is cleared.
    fn release_postings(&mut self);
    /// Yield populated kinds in vocabulary order.
    fn kinds<'a>(&self, columns: &'a FileColumns) -> impl Iterator<Item = KindBits> + 'a;
    /// Test whether this grammar kind occurs.
    fn presence_of(&self, columns: &FileColumns, kind: KindBits) -> Presence;
    /// Test whether a file contains any grammar kind requested by the clause.
    fn intersects(&self, columns: &FileColumns, clause: &KindsPresent) -> Presence;
    /// Resolve the node or token range containing this element.
    fn form_of(&self, columns: &FileColumns, at: Position) -> ElementForm;
    /// Append the embedded roots belonging to this host.
    fn child_rows<'a>(
        &self,
        columns: &'a FileColumns,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Read the ordered start postings for a byte offset.
    fn starting_at<'a>(
        &self,
        columns: &'a FileColumns,
        at: Offset,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Read the ordered end postings for a byte offset.
    fn ending_at<'a>(
        &self,
        columns: &'a FileColumns,
        at: Offset,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Resolve a recorded token spelling.
    fn decoded_of<'a>(&self, columns: &'a FileColumns, at: Position) -> TokenText<'a>;
    /// Resolve a named property in the recorded text.
    fn property_of<'a>(
        &self,
        columns: &'a FileColumns,
        at: Position,
        property: PropertyId,
    ) -> PropertyText<'a>;
}
