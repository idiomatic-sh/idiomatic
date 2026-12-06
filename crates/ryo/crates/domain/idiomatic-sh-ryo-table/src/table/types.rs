//! Logical table data and symbol dictionaries.

use rustc_hash::FxHashMap;
use std::rc::Rc;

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
pub struct CellWord(pub(super) u64);

// A borrowed [CellWord] must hash identically to the reference engine's [u64],
// including the hasher call boundaries for empty and multiword slices.
impl std::hash::Hash for CellWord {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        self.0.hash(state);
    }
    fn hash_slice<H>(words: &[Self], state: &mut H)
    where
        H: std::hash::Hasher,
    {
        use zerocopy::IntoBytes as _;
        state.write(words.as_bytes());
    }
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
pub struct Count(pub(super) usize);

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
pub struct Position(pub(super) u32);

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
pub struct Offset(pub(super) u32);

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
pub struct NameText<'a>(pub(super) &'a str);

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
pub struct ColumnName(pub(super) Box<str>);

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

/// The dictionary captured for one bound relation.
#[derive(Clone, Debug)]
pub struct WordMap {
    /// File dictionary identifiers index contiguous run identifiers.
    pub(super) prefix: Vec<u32>,
    /// Shared reserved entries and the fallback identifier.
    pub(super) reserved: ReservedWords,
}

/// The reserved translations and fallback word for a run.
#[derive(Clone, Debug)]
pub struct ReservedWords {
    /// Run identifiers keyed by their representable reserved input.
    pub(super) words: Rc<FxHashMap<Half, u32>>,
    /// The run's missing-word identifier.
    pub(super) absent: u32,
}
