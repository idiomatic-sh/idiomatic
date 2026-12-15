//! Source coordinates, file bytes and their domain representations.

use ryo_table::table::types::Offset;
/// Measurement points recorded by the coordinate service.
pub(super) enum TreePoint {
    /// File-local work is complete and the same allocation can serve the next file.
    NextFile,
    /// First valid offset requires indexing the file's line breaks.
    LineStarts,
}

/// One-based line number.
///
/// ```compile_fail,E0603
/// let _value = ryo_tree::locate::types::Line(1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Line(LineStorage);

impl From<u32> for Line {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<Line> for u32 {
    fn from(value: Line) -> Self {
        value.0
    }
}

/// One-based character position within a line.
///
/// ```compile_fail,E0603
/// let _value = ryo_tree::locate::types::LineColumn(1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LineColumn(LineColumnStorage);

impl From<u32> for LineColumn {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<LineColumn> for u32 {
    fn from(value: LineColumn) -> Self {
        value.0
    }
}

/// A file's source bytes borrowed while placing an offset.
#[derive(Clone, Copy, Debug)]
pub struct PlaceBytes<'a>(&'a [u8]);

impl<'a> From<&'a [u8]> for PlaceBytes<'a> {
    fn from(value: &'a [u8]) -> Self {
        Self(value)
    }
}

impl<'a> From<PlaceBytes<'a>> for &'a [u8] {
    fn from(value: PlaceBytes<'a>) -> Self {
        value.0
    }
}

/// Result of placing a byte offset in a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A one-based line and character column.
    At {
        /// Line containing the offset.
        line: Line,
        /// Column on that line.
        column: LineColumn,
    },
    /// The offset is past the end of the file.
    Missing,
}

/// Native storage of the one-based coordinate.
type LineStorage = u32;

/// Native storage of the one-based coordinate.
type LineColumnStorage = u32;

/// Line starts and the last query position belong to exactly one current source file.
#[derive(Clone, Debug)]
pub(super) struct LineIndex {
    /// Indexed byte offsets, including the first line.
    pub offsets: Vec<Offset>,
    /// Zero-based line containing the previous valid query.
    pub last: LineSlot,
}
/// Native index into one worker's line starts.
type LineSlot = usize;
