//! Schema for position-indexed storage shared by the reader and writer.
use ryo_table::row_lookup::types::ColumnIndex;
use ryo_table::table::types::{ByteSpan, Count, Position};
use std::ops::Range;
use std::sync::OnceLock;
/// Native address of an item within a contiguous storage column.
type StorageIndex = usize;
/// Start offset into the flattened kind-posting array.
type PostingOffset = u32;
/// Whether the flat per-kind CSR index matches the current `kind` column.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PostingState {
    /// New elements were written since the last CSR build.
    Stale,
    /// The CSR offsets and positions match every written element.
    Ready,
}
/// Flat per-kind compressed sparse row posting index reused across files.
pub(crate) struct KindPostings {
    /// Exclusive prefix sums per kind; bucket `k` spans `offsets[k]..offsets[k + 1]`.
    pub offsets: Vec<PostingOffset>,
    /// Element positions grouped by kind in ascending pre-order within each bucket.
    pub positions: Vec<Position>,
    /// Synchronization state between `offsets`/`positions` and the `kind` column.
    pub state: PostingState,
}
impl KindPostings {
    /// Initialize an empty stale CSR index.
    pub(crate) fn empty() -> Self {
        Self {
            offsets: Vec::new(),
            positions: Vec::new(),
            state: PostingState::Stale,
        }
    }
}
/// Borrowed bytes of a written UTF-8 spelling.
pub(crate) type Spelling<'a> = &'a str;
/// One appended embedded tree in host/child order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AttachedChild {
    /// Source element containing the embedded language.
    pub host: Position,
    /// First position of the embedded tree.
    pub root: Position,
}
/// Ordered position and range columns describing one file’s topology.
pub(crate) struct Topology {
    /// Lazily built posting list by source start offset.
    pub by_start: OnceLock<ColumnIndex>,
    /// Lazily built posting list by source end offset.
    pub by_end: OnceLock<ColumnIndex>,
    /// Attached roots indexed by host then position.
    pub attached: OnceLock<Vec<AttachedChild>>,

    /// Parent position by element.
    pub parent: Vec<Position>,
    /// Exclusive preorder node bound by element.
    pub subtree_end: Vec<Position>,
    /// Original byte range by element.
    pub span: Vec<ByteSpan>,
    /// Range in the flattened source-order child column.
    pub child_range: Vec<Range<Position>>,
    /// Children of each node in source order.
    pub children: Vec<Position>,
    /// Flat per-kind CSR posting lists for each encountered grammar kind.
    pub by_kind: KindPostings,
    /// Posting lists for each encountered field.
    pub by_field: Vec<Vec<Position>>,
    /// Number of nodes before the file’s own token segment.
    pub nodes: Count,
    /// Inferred elements, which need no source placement in diagnostic reports.
    pub implied: ImpliedPositions,
    /// Nearest matching ancestor per set and position.
    pub enclosing: Vec<Vec<Position>>,
}
impl Topology {
    /// Initialize empty topology columns.
    pub(crate) fn empty() -> Self {
        Self {
            by_start: OnceLock::new(),
            by_end: OnceLock::new(),
            attached: OnceLock::new(),
            parent: Vec::new(),
            subtree_end: Vec::new(),
            span: Vec::new(),
            child_range: Vec::new(),
            children: Vec::new(),
            by_kind: KindPostings::empty(),
            by_field: Vec::new(),
            nodes: Count::ZERO,
            implied: ImpliedPositions::empty(),
            enclosing: Vec::new(),
        }
    }
}

/// Most recently recorded implied element position.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LatestImplied {
    /// No implied elements have been recorded in this file.
    None,
    /// Highest implied element position recorded so far.
    At(Position),
}

/// A parser appends inferred node positions in ascending order. Keeping the
/// latest position directly lets all later ordinary elements skip the search.
pub(crate) struct ImpliedPositions {
    /// The last inferred element, including the single-element case.
    pub latest: LatestImplied,
    /// Earlier inferred positions in source order.
    pub previous: Vec<Position>,
}
impl ImpliedPositions {
    /// Initialize empty implied position storage.
    pub(crate) fn empty() -> Self {
        Self {
            latest: LatestImplied::None,
            previous: Vec::new(),
        }
    }
}

/// Native representation of one static diagnostic spelling.
pub(crate) type DiagnosticCodeStorage = &'static str;

/// Numbering boundaries for an embedded segment.
#[derive(Debug)]
pub(crate) struct SegmentRange {
    /// Position of the host in the outer tree.
    pub host: Position,
    /// First mapped position in the embedded tree.
    pub root: Position,
    /// Exclusive end of the mapped positions.
    pub end: Position,
    /// First token following the segment’s node range.
    pub tokens: Position,
}

/// Range of UTF-8 bytes within one file text arena.
type ArenaRange = Range<StorageIndex>;

/// A decoded value indexed by its parser identity and kept in the common UTF-8 arena.
#[derive(Debug)]
pub(crate) struct TextRecord<Key> {
    /// Element position alone for token text; element and property for named values.
    pub key: Key,
    /// Byte range of the value in the arena.
    pub text: ArenaRange,
}

/// Sparse text for numbered tokens and for the single segment currently being parsed.
pub(crate) struct DecodedTokens {
    /// Positions that can already be read, in ascending element order.
    pub ready: Vec<TextRecord<Position>>,
    /// Relative token positions in the single segment currently being written.
    pub pending: Vec<TextRecord<Position>>,
}
impl DecodedTokens {
    /// Initialize empty decoded token storage.
    pub(crate) fn empty() -> Self {
        Self {
            ready: Vec::new(),
            pending: Vec::new(),
        }
    }
}
