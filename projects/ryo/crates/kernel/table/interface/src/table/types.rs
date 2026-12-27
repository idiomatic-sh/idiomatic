//! Primitive counts, byte offsets, spans, positions, and borrowed names.

/// Machine-width item count.
type CountStorage = usize;
/// Wire ordinal carried by a file position.
type PositionStorage = u32;
/// Wire ordinal carried by a byte offset.
type OffsetStorage = u32;
/// Text borrowed from an already validated spelling.
type BorrowedSpelling<'a> = &'a str;

/// A count of logical items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Count(pub CountStorage);

impl Count {
    /// Zero logical items.
    pub const ZERO: Self = Self(0);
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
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

/// The borrowed text of a name.
///
/// ```compile_fail,E0308
/// use ryo_table::table::types::NameText;
/// let invalid = NameText(&[0xff_u8]);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameText<'a>(pub BorrowedSpelling<'a>);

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

/// A byte span in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ByteSpan {
    /// Where the span starts.
    pub start: Offset,
    /// Where the span ends.
    pub end: Offset,
}

impl ByteSpan {
    /// A missing span starts past its end.
    pub const NO_SPAN: Self = Self {
        start: Offset(u32::MAX),
        end: Offset(u32::MIN),
    };
}
