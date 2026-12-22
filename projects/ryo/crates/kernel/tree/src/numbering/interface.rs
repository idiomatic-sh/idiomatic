//! Measured numbering operations.
use super::types::{ActiveNode, StagedToken};
use crate::tree_read::types::{
    EmbeddedMapping, FieldCode, FileColumns, KindBits, KindsPresent, Presence, TokenProjection,
};
use ryo_table::table::types::{Count, Offset, Position};
/// Per-worker numbering operations on the parser columns.
pub trait NumberingServicePort: Clone + Send + Sync + 'static {
    /// Append one node in preorder.
    fn attach(
        &mut self,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
    );
    /// Complete the current node.
    fn close(&mut self, columns: &mut FileColumns, end: Offset);
    /// Queue a token until node positions are known.
    fn stage(
        &mut self,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
    ) -> StagedToken;
    /// Insert a live token into a closed node prefix, preserving parser order.
    fn project(&mut self, columns: &FileColumns, token: TokenProjection<'_>) -> Position;
    /// Merge pending tokens into a closed segment's topology.
    fn fill_tokens(&mut self, columns: &mut FileColumns);
    /// Remove the previous file's columns and reset staging for a plain file pass.
    fn reset(&mut self, columns: &mut FileColumns);
    /// Enable structural summaries for the active file pass.
    fn enable_structure(&mut self);
    /// Start an embedded segment under a host node.
    fn begin_embedded(&mut self, host: Position, mapping: EmbeddedMapping, root: Position);
    /// Return the currently open node position, if any.
    fn open_node(&self) -> ActiveNode;
    /// Return the largest logical offset visited in the current segment.
    fn cursor(&self) -> Offset;
    /// Report whether the active segment is embedded.
    fn embedded(&self) -> Presence;
    /// Release oversized storage after resetting a worker.
    fn trim(&mut self, columns: &mut FileColumns);
    /// Iterate the observed kinds.
    fn kinds<'a>(&self, set: &'a KindsPresent) -> impl Iterator<Item = KindBits> + 'a;
    /// Determine whether a kind occurs.
    fn presence_of(&self, set: &KindsPresent, kind: KindBits) -> Presence;
    /// Determine whether two sets have a common kind.
    fn intersects(&self, set: &KindsPresent, clause: &KindsPresent) -> Presence;
    /// Publish one ordered posting per element.
    ///
    /// # Panics
    /// The number of elements must fit the grammar position type.
    fn publish(&mut self, columns: &mut FileColumns) -> Count;
}
