//! Token slots and worker-local staging state for numbering.
use crate::tree_read::types::{ChildOrdinal, EmbeddedMapping, FieldCode, KindBits};
use rustc_hash::FxHashMap;
use ryo_table::table::types::{ByteSpan, Offset, Position};
/// Native offset into pending parser storage.
type StagingOffset = usize;
/// Failure merging pending tokens into their segment's mixed child lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MergeFault;

/// A token needs a parent to be recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedToken {
    /// The offset into the pending token segment.
    Pending(Position),
    /// No parent element is open.
    Outside,
}

/// Innermost syntax node open in the current parser segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveNode {
    /// Position of the innermost open node.
    Open(Position),
    /// No syntax node is currently open.
    Closed,
}

/// An open node and the beginning of its children in the staging buffer.
pub(super) struct OpenNode {
    /// Preorder position of the open node.
    pub position: Position,
    /// Ordinal to assign its next child.
    pub next: ChildOrdinal,
    /// Beginning of this node’s pending children.
    pub written: StagingOffset,
}

/// A token waits until all nodes of its segment have been numbered.
pub(super) struct PendingToken {
    /// Grammar kind.
    pub kind: KindBits,
    /// Field in the parent.
    pub field: FieldCode,
    /// Position of the parent.
    pub parent: Position,
    /// Order among its siblings.
    pub ordinal: ChildOrdinal,
    /// Mapped source byte range.
    pub span: ByteSpan,
}

/// Coordinates are either file-relative or mapped into an embedded host.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Segment {
    /// Use original file coordinates.
    File,
    /// Translate logical positions using the host and mapping.
    Embedded(Position, EmbeddedMapping),
}

/// Whether structure-summary columns have been requested.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Structure {
    /// Store ordinary element columns.
    Plain,
    /// Also populate enclosing and presence summaries.
    Structured,
}

/// Numbering of a child under its parent.
pub(super) struct ChildPlace {
    /// Position of the parent or of the root itself.
    pub parent: Position,
    /// Ordinal among that parent's children.
    pub ordinal: ChildOrdinal,
}

/// Reusable parser numbering state owned by one numbering worker.
pub(super) struct Staging {
    /// Currently open nodes in parser nesting order.
    pub open: Vec<OpenNode>,
    /// Child nodes whose parent has not yet reserved its child range.
    pub written: Vec<Position>,
    /// Tokens waiting for final segment positions.
    pub pending: Vec<PendingToken>,
    /// Next child ordinal for each host with embedded roots in this file.
    pub attachments: FxHashMap<Position, ChildOrdinal>,
    /// Current file or embedded coordinate mapping.
    pub segment: Segment,
    /// Initial position of the current segment.
    pub segment_start: Position,
    /// Largest logical offset visited in this segment.
    pub cursor: Offset,
    /// Structural summaries requested for this walk.
    pub mode: Structure,
}
