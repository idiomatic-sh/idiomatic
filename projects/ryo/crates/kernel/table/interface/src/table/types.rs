//! Logical table data and symbol dictionaries.

use rustc_hash::FxHashMap;
use std::sync::Arc;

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
/// use ryo_table::table::types::CellWord;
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
pub struct CellWord(pub CellWordStorage);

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
pub struct Count(pub CountStorage);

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
pub struct Position(pub PositionStorage);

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
pub struct Offset(pub OffsetStorage);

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
///
/// ```compile_fail,E0308
/// use ryo_table::table::types::NameText;
/// let invalid = NameText(&[0xff_u8]);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameText<'a>(pub BorrowedColumnSpelling<'a>);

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectSlice<'a> {
    /// Backing contiguous slice readable directly by row ordinal.
    Contiguous(&'a [CellWord]),
    /// Cursor performs per-cell translation or unpacking; call [`crate::column_read::interface::ColumnReadServicePort::at`].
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, PartialEq, Eq)]
pub struct WordMap {
    /// File dictionary identifiers index contiguous run identifiers.
    pub(super) prefix: Vec<Half>,
    /// Shared reserved entries and the fallback identifier.
    pub(super) reserved: ReservedWords,
}

/// The reserved translations and fallback word for a run.
#[derive(Clone, PartialEq, Eq)]
pub struct ReservedWords {
    /// Run identifiers keyed by their representable reserved input.
    pub(super) words: Arc<FxHashMap<Half, Half>>,
    /// The run's missing-word identifier.
    pub(super) absent: Half,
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

/// Whether the provider's file-local dictionary was captured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordBinding {
    /// The worker still needs a dictionary for a symbol read.
    Unbound,
    /// A dictionary is already installed.
    Bound,
}

/// Reusable contiguous buffer of row ordinals passed across table boundaries.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowBuffer(pub Vec<RowNumber>);

impl core::ops::Deref for RowBuffer {
    type Target = Vec<RowNumber>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for RowBuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<RowNumber>> for RowBuffer {
    fn from(value: Vec<RowNumber>) -> Self {
        Self(value)
    }
}

impl From<RowBuffer> for Vec<RowNumber> {
    fn from(value: RowBuffer) -> Self {
        value.0
    }
}

impl AsRef<[RowNumber]> for RowBuffer {
    fn as_ref(&self) -> &[RowNumber] {
        &self.0
    }
}

impl AsMut<[RowNumber]> for RowBuffer {
    fn as_mut(&mut self) -> &mut [RowNumber] {
        &mut self.0
    }
}

impl PartialEq<Vec<RowNumber>> for RowBuffer {
    fn eq(&self, other: &Vec<RowNumber>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[RowNumber; N]> for RowBuffer {
    fn eq(&self, other: &[RowNumber; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for RowBuffer {
    type Item = RowNumber;
    type IntoIter = std::vec::IntoIter<RowNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a RowBuffer {
    type Item = &'a RowNumber;
    type IntoIter = std::slice::Iter<'a, RowNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut RowBuffer {
    type Item = &'a mut RowNumber;
    type IntoIter = std::slice::IterMut<'a, RowNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<RowNumber> for RowBuffer {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = RowNumber>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<const N: usize> From<[RowNumber; N]> for RowBuffer {
    fn from(value: [RowNumber; N]) -> Self {
        Self(Vec::from(value))
    }
}

/// Owned contiguous column of cell words moved across table boundaries without copying.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellColumn(pub Vec<CellWord>);

impl core::ops::Deref for CellColumn {
    type Target = Vec<CellWord>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for CellColumn {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<CellWord>> for CellColumn {
    fn from(value: Vec<CellWord>) -> Self {
        Self(value)
    }
}

impl From<CellColumn> for Vec<CellWord> {
    fn from(value: CellColumn) -> Self {
        value.0
    }
}

impl AsRef<[CellWord]> for CellColumn {
    fn as_ref(&self) -> &[CellWord] {
        &self.0
    }
}

impl AsMut<[CellWord]> for CellColumn {
    fn as_mut(&mut self) -> &mut [CellWord] {
        &mut self.0
    }
}

impl PartialEq<Vec<CellWord>> for CellColumn {
    fn eq(&self, other: &Vec<CellWord>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[CellWord; N]> for CellColumn {
    fn eq(&self, other: &[CellWord; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for CellColumn {
    type Item = CellWord;
    type IntoIter = std::vec::IntoIter<CellWord>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a CellColumn {
    type Item = &'a CellWord;
    type IntoIter = std::slice::Iter<'a, CellWord>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut CellColumn {
    type Item = &'a mut CellWord;
    type IntoIter = std::slice::IterMut<'a, CellWord>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<CellWord> for CellColumn {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = CellWord>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<const N: usize> From<[CellWord; N]> for CellColumn {
    fn from(value: [CellWord; N]) -> Self {
        Self(Vec::from(value))
    }
}
