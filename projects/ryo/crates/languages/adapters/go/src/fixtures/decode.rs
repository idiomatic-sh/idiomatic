//! Cell value representations shared by `crate::fixtures::contract`.

use ryo_language::Integer;

/// One-based line and column coordinate in source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Point {
    /// One-based line number.
    pub(crate) line: u32,
    /// One-based byte column number.
    pub(crate) column: u32,
}

/// One decoded cell of a row.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Cell {
    /// Absent source span (`NO_SPAN`).
    Unlocated,
    /// Node position in its file's element table.
    Node(u32),
    /// Resolved symbol or closed-word text.
    Name(String),
    /// Unresolved value with its declared unknown reason name.
    Unknown(String),
    /// File path string.
    File(String),
    /// Source span as start and end `(line, column)` coordinates.
    Span(Point, Point),
    /// Signed 64-bit integer.
    Number(Integer),
    /// Boolean flag.
    Flag(bool),
}
