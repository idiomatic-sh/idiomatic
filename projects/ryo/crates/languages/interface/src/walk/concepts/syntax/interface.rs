//! The worker owns the grammar and cell encoder. Reads borrow a completed file tree.
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_table::table::types::{NameText, Position};
use ryo_tree::tree_read::types::FileColumns;
/// The worker owns the grammar and cell encoder. Reads borrow a completed file tree.
pub trait SyntaxServicePort {
    /// Ordered names indexed by the same codes used to write the tree.
    fn vocabulary(&self) -> WalkVocabulary;

    /// Encode a file and position as the identifier used by relation rows.
    fn node(&self, file: FileId, at: Position) -> NodeId;

    /// Look up the grammar name for a tree element.
    fn kind(&self, table: &FileColumns, at: Position) -> NameText<'static>;

    /// Borrow a token's exact bytes. Return an empty slice for non-tokens or unavailable spans.
    fn token_text<'a>(
        &self,
        table: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
    ) -> ByteSlice<'a>;
}
