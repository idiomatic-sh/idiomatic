//! Mutable state while a parser writes a file.
/// Native offset into the parser’s pending storage.
type StagingOffset = usize;
use crate::tree_read::types::{ChildOrdinal, EmbeddedMapping, FieldCode, FileTree, KindBits};
use ryo_table::{ByteSpan, Count, Offset, Position};

/// One parse pass over a worker's reusable tree.
#[expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "the numbering and writer roles share private per-file parser state"
)]
pub struct FileTreeWriter<'t, I = instrumentation::Off> {
    /// File whose columns this parser exclusively owns.
    pub(crate) tree: &'t mut FileTree<I>,
    /// Size of the grammar vocabulary.
    pub(crate) kinds: Count,
    /// Currently open nodes in parser nesting order.
    pub(crate) open: Vec<OpenNode>,
    /// Child nodes whose parent has not yet reserved its child range.
    pub(crate) written: Vec<Position>,
    /// Tokens waiting for final segment positions.
    pub(crate) pending: Vec<PendingToken>,
    /// Current file or embedded coordinate mapping.
    pub(crate) segment: Segment,
    /// Initial position of the current segment.
    pub(crate) segment_start: Position,
    /// Largest logical offset visited in this segment.
    pub(crate) cursor: Offset,
    /// Whether the columns have been lent to a reader.
    pub(crate) state: Completion,
    /// Logical text of the current embedded source.
    pub(crate) logical: LogicalSource,
    /// Structural summaries requested for this walk.
    pub(crate) mode: Structure,
}

/// An open node and the beginning of its children in the staging buffer.
pub(crate) struct OpenNode {
    /// Preorder position of the open node.
    pub position: Position,
    /// Ordinal to assign its next child.
    pub next: ChildOrdinal,
    /// Beginning of this node’s pending children.
    pub written: StagingOffset,
}

/// A token waits until all nodes of its segment have been numbered.
pub(crate) struct PendingToken {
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
pub(crate) enum Segment {
    /// Use original file coordinates.
    File,
    /// Translate logical positions using the host and mapping.
    Embedded(Position, EmbeddedMapping),
}
/// Whether structure-summary columns have been requested.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Structure {
    /// Store ordinary element columns.
    Plain,
    /// Also populate enclosing and presence summaries.
    Structured,
}
/// Indicates whether a writer still has a pass to finalize.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Completion {
    /// Parser may still append elements.
    Open,
    /// Columns were finalized for public reads.
    Finished,
}

/// Owned logical spelling of an embedded parse segment.
type LogicalSource = String;
