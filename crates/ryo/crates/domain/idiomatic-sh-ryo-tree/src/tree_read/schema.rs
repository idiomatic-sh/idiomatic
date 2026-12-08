//! Schema for position-indexed storage shared by the reader and writer.
use ryo_table::{ByteSpan, ColumnIndex, Count, IndexKey, IndexSpare, Offset, Position};
use std::sync::{Mutex, OnceLock};
/// Native address of an item within a contiguous storage column.
type StorageIndex = usize;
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
#[derive(Default)]
pub(crate) struct Topology {
    /// Lazily built posting list by source start offset.
    pub by_start: OnceLock<ColumnIndex>,
    /// Lazily built posting list by source end offset.
    pub by_end: OnceLock<ColumnIndex>,
    /// Reusable buffers shared by the two lazy indexes.
    pub spare: Mutex<IndexSpare>,
    /// Attached roots indexed by host then position.
    pub attached: OnceLock<Vec<AttachedChild>>,

    /// Parent position by element.
    pub parent: Vec<Position>,
    /// Exclusive preorder node bound by element.
    pub subtree_end: Vec<Position>,
    /// Original byte range by element.
    pub span: Vec<ByteSpan>,
    /// Range in the flattened source-order child column.
    pub child_range: Vec<std::ops::Range<Position>>,
    /// Children of each node in source order.
    pub children: Vec<Position>,
    /// Posting lists for each encountered grammar kind.
    pub by_kind: Vec<Vec<Position>>,
    /// Posting lists for each encountered field.
    pub by_field: Vec<Vec<Position>>,
    /// Number of nodes before the file’s own token segment.
    pub nodes: Count,
    /// Inferred elements, which need no source placement in diagnostic reports.
    pub implied: ImpliedPositions,
    /// Nearest matching ancestor per set and position.
    pub enclosing: Vec<Vec<Position>>,
}

/// A parser appends inferred node positions in ascending order. Keeping the
/// latest position directly lets all later ordinary elements skip the search.
#[derive(Default)]
pub(crate) struct ImpliedPositions {
    /// The last inferred element, including the single-element case.
    pub latest: Option<Position>,
    /// Earlier inferred positions in source order.
    pub previous: Vec<Position>,
}

/// Native representation of one static diagnostic spelling.
pub(crate) type DiagnosticCodeStorage = &'static str;

/// Little-endian storage for a child ordinal.
pub(crate) type EncodedOrdinal = [u8; 4];

/// Little-endian storage for a kind bits.
pub(crate) type EncodedKind = [u8; 2];

/// Little-endian storage for a field code.
pub(crate) type EncodedField = [u8; 2];

/// Little-endian storage for a property id.
pub(crate) type EncodedProperty = [u8; 2];
/// Numbering boundaries for an embedded segment.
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
type ArenaRange = std::ops::Range<StorageIndex>;

/// A decoded value indexed by its parser identity and kept in the common UTF-8 arena.
pub(crate) struct TextRecord<Key> {
    /// Element position alone for token text; element and property for named values.
    pub key: Key,
    /// Byte range of the value in the arena.
    pub text: ArenaRange,
}

/// Sparse text for numbered tokens and for the single segment currently being parsed.
#[derive(Default)]
pub(crate) struct DecodedTokens {
    /// Positions that can already be read, in ascending element order.
    pub ready: Vec<TextRecord<Position>>,
    /// Relative token positions in the single segment currently being written.
    pub pending: Vec<TextRecord<Position>>,
}

/// Checked UTF-8 bytes of one static parser diagnostic identifier.
pub(crate) type EncodedCode<const N: usize> = [u8; N];

/// Lazily build and then borrow one selected file-offset index.
pub(super) fn offsets<'t, I>(
    topology: &'t Topology,
    indexes: &ryo_table::IndexBuilder<I>,
    cache: &'t OnceLock<ColumnIndex>,
    at: Offset,
    choose: fn(ByteSpan) -> Offset,
) -> impl Iterator<Item = Position> + 't
where
    I: instrumentation::Instruments,
{
    let index = cache.get_or_init(|| {
        let mut spare = topology
            .spare
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        indexes.build(
            topology
                .span
                .iter()
                .map(|span| IndexKey::from(u64::from(u32::from(choose(*span))))),
            &mut spare,
        )
    });
    ryo_table::row_lookup::service::get(index, IndexKey::from(u64::from(u32::from(at))))
        .0
        .iter()
        .map(|row| Position::from(u32::from(*row)))
}

/// Convert a stored element position to its column index.
pub(crate) fn slot(id: Position) -> StorageIndex {
    usize::try_from(u32::from(id)).unwrap_or(usize::MAX)
}

/// Saturating grammar position assigned to an element slot.
pub(crate) fn position(index: StorageIndex) -> Position {
    Position::from(u32::try_from(index).unwrap_or(u32::MAX))
}
