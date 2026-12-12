//! Logical table data and symbol dictionaries.

use rustc_hash::FxHashMap;
use std::sync::Arc;

/// UTF-8 bytes of a statically sized column name.
pub(super) type EncodedColumnName<const N: usize> = [u8; N];
/// Little-endian wire representation of a table cell.
pub(super) type EncodedCellWord = [u8; 8];
/// Machine-width encoding of a table count.
pub(super) type EncodedCount = [u8; size_of::<usize>()];
/// Fixed-width little-endian table position.
pub(super) type EncodedPosition = [u8; 4];

/// Unsigned storage of one table cell word.
type CellWordStorage = u64;
/// Machine-width item count stored in a table.
type CountStorage = usize;
/// Wire ordinal carried by a file position.
type PositionStorage = u32;
/// Wire ordinal carried by a byte offset.
type OffsetStorage = u32;
/// Text borrowed from an already validated column name.
type BorrowedColumnSpelling<'a> = &'a str;
/// Owned storage retained by a column name.
type OwnedColumnSpelling = Box<str>;

/// One cell word interpreted according to its column kind.
///
/// ```
/// use ryo_table::CellWord;
/// assert!(CellWord::from(1) < CellWord::from(2));
/// ```
#[repr(transparent)]
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    zerocopy::IntoBytes,
    zerocopy::Immutable,
)]
pub struct CellWord(CellWordStorage);

/// Wrap the storage used by the cell word.
pub(super) const fn wrap_cell_word(value: CellWordStorage) -> CellWord {
    CellWord(value)
}

impl From<u64> for CellWord {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<CellWord> for u64 {
    fn from(value: CellWord) -> Self {
        value.0
    }
}

/// One half of a cell word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Half(u32);

impl From<u32> for Half {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<Half> for u32 {
    fn from(value: Half) -> Self {
        value.0
    }
}

/// A count of logical items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Count(CountStorage);

/// Wrap the storage used by the count.
pub(super) const fn wrap_count(value: CountStorage) -> Count {
    Count(value)
}

impl From<usize> for Count {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<Count> for usize {
    fn from(value: Count) -> Self {
        value.0
    }
}

/// The position of an element in a file tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Position(PositionStorage);

/// Wrap the storage used by the position.
pub(super) const fn wrap_position(value: PositionStorage) -> Position {
    Position(value)
}

impl From<u32> for Position {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<Position> for u32 {
    fn from(value: Position) -> Self {
        value.0
    }
}

/// A byte offset in a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Offset(OffsetStorage);

/// Wrap the storage used by the offset.
pub(super) const fn wrap_offset(value: OffsetStorage) -> Offset {
    Offset(value)
}

impl From<u32> for Offset {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<Offset> for u32 {
    fn from(value: Offset) -> Self {
        value.0
    }
}

/// The ordinal of a table column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColumnNumber(u32);

impl From<u32> for ColumnNumber {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ColumnNumber> for u32 {
    fn from(value: ColumnNumber) -> Self {
        value.0
    }
}

/// The number of rows in a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowCount(usize);

impl From<usize> for RowCount {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<RowCount> for usize {
    fn from(value: RowCount) -> Self {
        value.0
    }
}

/// The ordinal of a table row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowNumber(u32);

impl From<u32> for RowNumber {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<RowNumber> for u32 {
    fn from(value: RowNumber) -> Self {
        value.0
    }
}

/// The borrowed text of a name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameText<'a>(BorrowedColumnSpelling<'a>);

/// Borrow a column spelling for a checked name.
pub(super) const fn wrap_name(text: BorrowedColumnSpelling<'_>) -> NameText<'_> {
    NameText(text)
}

impl<'a> From<&'a str> for NameText<'a> {
    fn from(value: &'a str) -> Self {
        Self(value)
    }
}

impl<'a> From<NameText<'a>> for &'a str {
    fn from(value: NameText<'a>) -> Self {
        value.0
    }
}

/// The owned spelling of a column.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColumnName(pub(super) OwnedColumnSpelling);

impl AsRef<str> for ColumnName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A byte span in a file; a span cell holds one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ByteSpan {
    /// Where the span starts.
    pub start: Offset,
    /// Where the span ends.
    pub end: Offset,
}

/// The coordinator's map from a carried block's file numbers to the run's, for `renumber`.
#[derive(Clone, Copy, Debug)]
pub struct FileRenumbering<'a>(pub &'a [Half]);

/// The map from a file's or a block's word numbers to the run's, for `renumber` and `WordMap`.
#[derive(Clone, Copy, Debug)]
pub struct WordRenumbering<'a>(pub &'a [Half]);

/// The rows of one key, borrowed from a table's or an index's own row list.
#[derive(Clone, Copy, Debug)]
pub struct MatchedRows<'a>(pub &'a [RowNumber]);

/// Whether a probed row is the one sought; `Hit` stops `find`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowHit {
    /// The row is the one sought: stop.
    Hit,
    /// Continue searching subsequent rows.
    Miss,
}

/// Contiguous cell slice view when a column cursor needs no per-cell translation.
#[derive(Clone, Copy, Debug)]
pub enum DirectSlice<'a> {
    /// Backing contiguous slice readable directly by row ordinal.
    Contiguous(&'a [CellWord]),
    /// Cursor performs per-cell translation or unpacking; call [`crate::ColumnRead::at`].
    Translated,
}

/// Which pieces a key can be in (build 139's `can_probe`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyReach {
    /// The key names its file: only that file's pieces are read.
    FilePieces,
    /// Every piece is read.
    EveryPiece,
}

/// One column of a shape.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShapeColumn {
    /// The column's name, checked once at prep.
    pub name: ColumnName,
    /// What its cells mean.
    pub kind: CellKind,
}

/// What a column's cell words mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CellKind {
    /// A tree element (`Position`).
    Node,
    /// A run text number.
    Symbol,
    /// A file number.
    File,
    /// A byte span.
    Span,
    /// A number.
    Number,
    /// A flag.
    Flag,
}

/// The location retained with an answer row.
#[derive(Clone, Copy, Debug)]
pub struct AnswerLocation {
    /// The located line.
    pub line: Half,
    /// The located column.
    pub column: Half,
}

/// Repeat comparison of two populations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopulationEquality {
    /// Both populations agree for repeat admission.
    Same,
    /// Their schema, size, home or contents differ.
    Different,
}

/// The dictionary captured for one bound relation.
#[derive(Clone)]
pub struct WordMap(FileDictionary);

/// Internal representation for file-local word translation.
#[derive(Clone, Debug)]
pub(super) struct FileDictionary {
    /// File dictionary identifiers index contiguous run identifiers.
    pub prefix: Vec<Half>,
    /// Shared reserved entries and the fallback identifier.
    pub reserved: ReservedWords,
}

impl From<FileDictionary> for WordMap {
    fn from(storage: FileDictionary) -> Self {
        Self(storage)
    }
}

impl AsRef<FileDictionary> for WordMap {
    fn as_ref(&self) -> &FileDictionary {
        &self.0
    }
}

impl AsMut<FileDictionary> for WordMap {
    fn as_mut(&mut self) -> &mut FileDictionary {
        &mut self.0
    }
}

/// The reserved translations and fallback word for a run.
#[derive(Clone)]
pub struct ReservedWords(ReservedDictionary);

/// Internal representation for reserved word translation.
#[derive(Clone, Debug)]
pub(super) struct ReservedDictionary {
    /// Run identifiers keyed by their representable reserved input.
    pub words: Arc<FxHashMap<Half, Half>>,
    /// The run's missing-word identifier.
    pub absent: Half,
}

impl From<ReservedDictionary> for ReservedWords {
    fn from(storage: ReservedDictionary) -> Self {
        Self(storage)
    }
}

impl AsRef<ReservedDictionary> for ReservedWords {
    fn as_ref(&self) -> &ReservedDictionary {
        &self.0
    }
}

impl AsMut<ReservedDictionary> for ReservedWords {
    fn as_mut(&mut self) -> &mut ReservedDictionary {
        &mut self.0
    }
}

/// Contents of one packed column in its original position.
#[derive(Debug, PartialEq, Eq)]
pub enum PackedColumn {
    /// Preserve the store's source column, including its compact representation.
    Original,
    /// A single repeated word, including the absent word for an unobserved column.
    Constant(CellWord),
    /// Already translated words owned by the packing store, which can compact them or retain their allocation.
    Translated(Vec<CellWord>),
}

/// Dictionary work measured at column granularity.
#[derive(strum::IntoStaticStr)]
pub(super) enum TranslationPoint {
    /// Translate a column of file-local IDs into run IDs.
    #[strum(serialize = "table.word_map.translate")]
    Column,
}
