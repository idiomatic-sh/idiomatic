//! Coordinate, parent and bucket numbering during one write pass.
use crate::tree_read::types::{ChildOrdinal, FieldCode, KindBits};
use ryo_table::{ByteSpan, Offset, Position};

/// Parent and zero-based child position assigned to a written element.
pub(crate) struct ChildPlace {
    /// Position of the parent or of the root itself.
    pub parent: Position,
    /// Ordinal among that parent's children.
    pub ordinal: ChildOrdinal,
}
/// Attach public positions and ordered postings to one parser event.
pub(crate) trait Numbering<I> {
    /// Assign the next ordinal under the current parent.
    fn assign_child(&mut self, id: Position) -> ChildPlace;
    /// Map a logical byte range onto the current file.
    fn map_span(&self, start: Offset, end: Offset) -> ByteSpan;
    /// Publish one element into field and requested structural indexes.
    fn record_element(&mut self, id: Position, parent: Position, kind: KindBits, field: FieldCode);
    /// Publish the kind index once per distinct sequence of elements.
    fn publish_postings(&mut self)
    where
        I: instrumentation::Instruments;
}
