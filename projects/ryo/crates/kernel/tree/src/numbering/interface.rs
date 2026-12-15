//! Measured numbering operations.
use crate::tree_read::types::{FieldCode, FileColumns, KindBits, KindsPresent, Presence, Staging};
use ryo_table::table::types::Count;
use ryo_table::table::types::Offset;
/// Per-worker numbering operations on the parser columns.
pub trait NumberingServicePort: Clone + Send + Sync + 'static {
    /// Append one node in preorder.
    fn attach(
        &self,
        stage: &mut Staging,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
    );
    /// Complete the current node.
    fn close(&self, stage: &mut Staging, columns: &mut FileColumns, end: Offset);
    /// Queue a token until node positions are known.
    fn stage(
        &self,
        stage: &mut Staging,
        columns: &mut FileColumns,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
    ) -> super::types::StagedToken;
    /// Remove the previous file's columns.
    fn reset(&self, columns: &mut FileColumns);
    /// Release oversized storage after resetting a worker.
    fn trim(&self, stage: &mut Staging, columns: &mut FileColumns);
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
    fn publish(&self, stage: &mut Staging, columns: &mut FileColumns) -> Count;
}
