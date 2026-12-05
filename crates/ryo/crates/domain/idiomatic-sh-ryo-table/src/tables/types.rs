//! Logical cells, rows, columns and their ordinals.

pub use super::cell_word::value::CellWord;
pub use super::column_name::value::ColumnName;
pub use super::column_number::value::ColumnNumber;
pub use super::count::value::Count;
pub use super::half::value::Half;
pub use super::name_text::value::NameText;
pub use super::offset::value::Offset;
pub use super::position::value::Position;
pub use super::row_count::value::RowCount;
pub use super::row_number::value::RowNumber;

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
