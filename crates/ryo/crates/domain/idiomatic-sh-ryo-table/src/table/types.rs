//! Logical cells, rows, columns and grouping keys.

use super::constants::{EMPTY_NAME, INLINE};
use core::{
    borrow::Borrow,
    hash::{Hash, Hasher},
};

/// One cell word interpreted according to its column kind.
///
/// ```
/// use ryo_table::CellWord;
/// assert!(CellWord::from(1) < CellWord::from(2));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellWord(u64);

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

impl CellWord {
    /// Constructs the value from its little-endian encoding.
    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; 8]) -> Self {
        Self(u64::from_le_bytes(bytes))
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
pub struct Count(usize);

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

impl Count {
    /// Constructs the value from its little-endian encoding.
    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; size_of::<usize>()]) -> Self {
        Self(usize::from_le_bytes(bytes))
    }
}

/// The position of an element in a file tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Position(u32);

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

impl Position {
    /// Constructs the value from its little-endian encoding.
    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; 4]) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

/// A byte offset in a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Offset(u32);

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

impl Offset {
    /// Constructs the value from its little-endian encoding.
    #[must_use]
    pub(crate) const fn from_le_bytes(bytes: [u8; 4]) -> Self {
        Self(u32::from_le_bytes(bytes))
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
pub struct NameText<'a>(&'a str);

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

impl<'a> NameText<'a> {
    /// Constructs a name from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if the bytes are invalid UTF-8.
    #[must_use]
    pub const fn literal<const N: usize>(bytes: &'a [u8; N]) -> Self {
        let (name, valid) = match str::from_utf8(bytes) {
            Ok(name) => (name, true),
            Err(_) => (EMPTY_NAME, false),
        };
        assert!(valid, "names must be UTF-8");
        Self(name)
    }
}

/// The owned spelling of a column.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColumnName(Box<str>);

impl From<String> for ColumnName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<ColumnName> for String {
    fn from(value: ColumnName) -> Self {
        value.0.into_string()
    }
}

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
    /// Go on to the next row.
    Miss,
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
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// Inline storage for common keys and an owned vector for wider rows.
#[derive(Clone, Debug)]
enum Storage {
    /// Active prefix followed by unused inline words.
    Inline(u8, [CellWord; INLINE]),
    /// All words for a wide row key.
    Heap(Vec<CellWord>),
}

/// A row key holding up to four words inline.
#[derive(Clone, Debug)]
pub struct InlineKey(Storage);

impl InlineKey {
    /// Copies a key, allocating only for rows wider than the inline capacity.
    #[must_use]
    pub fn of(cells: &[CellWord]) -> Self {
        let mut inline = [CellWord::default(); INLINE];
        if let Some(prefix) = inline.get_mut(..cells.len()) {
            prefix.copy_from_slice(cells);
            Self(Storage::Inline(
                u8::try_from(cells.len()).unwrap_or_default(),
                inline,
            ))
        } else {
            Self(Storage::Heap(cells.to_vec()))
        }
    }
}

impl Borrow<[CellWord]> for InlineKey {
    fn borrow(&self) -> &[CellWord] {
        match &self.0 {
            Storage::Inline(len, words) => words.get(..usize::from(*len)).unwrap_or_default(),
            Storage::Heap(words) => words,
        }
    }
}

impl PartialEq for InlineKey {
    fn eq(&self, other: &Self) -> bool {
        <Self as Borrow<[CellWord]>>::borrow(self) == <Self as Borrow<[CellWord]>>::borrow(other)
    }
}

impl Eq for InlineKey {}

impl Hash for InlineKey {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        <Self as Borrow<[CellWord]>>::borrow(self).hash(state);
    }
}
