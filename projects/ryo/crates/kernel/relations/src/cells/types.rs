//! Cells data and conversions.
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, Offset};

/// Unsigned half of the 64-bit node and span representation.
type WordHalf = u32;
/// The four bytes of the external file identifier.
pub(super) type FileBytes = [u8; 4];
/// The eight bytes of the external signed integer.
pub(super) type IntegerBytes = [u8; 8];

/// A yes or no a relation holds as a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Flag {
    /// Lowered.
    Lowered,
    /// Yes.
    Raised,
}

/// Whether the parser assigned a real source location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Locatedness {
    /// A real source interval.
    Located,
    /// The parser supplied no source interval.
    Absent,
}

/// One cell of a row, typed by what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Value {
    /// A node.
    Node(NodeId),
    /// A name, in the file being read.
    Symbol(Symbol),
    /// A name that left its file.
    Name(Name),
    /// Its rows are read for one file at a time.
    File(FileId),
    /// A stretch of a file.
    Span(ByteSpan),
    /// A whole number.
    Number(Integer),
    /// A yes or no.
    Flag(Flag),
}

/// A file of the repository, numbered in the order the run met it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(u32);

impl From<u32> for FileId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<FileId> for u32 {
    fn from(value: FileId) -> Self {
        value.0
    }
}
/// Attach the checked file id representation.
pub(super) const fn wrap_file_id(value: WordHalf) -> FileId {
    FileId(value)
}

/// A whole number a relation holds as a cell, positive or negative.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Integer(i64);

impl From<i64> for Integer {
    fn from(value: i64) -> Self {
        Self(value)
    }
}
impl From<Integer> for i64 {
    fn from(value: Integer) -> Self {
        value.0
    }
}

/// A node of a file: the file in the high half, where the node starts in the low half.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u64);

impl From<u64> for NodeId {
    fn from(value: u64) -> Self {
        Self(value)
    }
}
impl From<NodeId> for u64 {
    fn from(value: NodeId) -> Self {
        value.0
    }
}

/// Where the text of a name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// In the bytes of the file it was read from.
    Source,
    /// In the text the worker made while evaluating, which the worker keeps for the whole run.
    Derived(WorkerNumber),
}

/// A name that left its file: the hash of its text, and the number of the place that says where the text is. Across files the
/// spike compares names by the hash alone, and so do the cells here, after a check that no two spellings share a hash (`check_spellings`); within a file a name is its symbol, which interning makes
/// exact (hash, then the text on a hit). Packed to twelve bytes, so a value takes sixteen.
#[derive(Clone, Copy, Debug)]
#[repr(C, packed(4))]
pub struct Name {
    /// Hash of the original UTF-8 spelling.
    pub hash: TextHash,
    /// Location of the spelling in the originating name table.
    pub place: PlaceNumber,
}

/// Where the text of a name that left its file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamePlace {
    /// Owner of the referenced spelling.
    pub origin: Origin,
    /// File containing the spelling.
    pub file: FileId,
    /// Beginning of the spelling, in bytes.
    pub start: Offset,
    /// Exclusive byte offset after the spelling.
    pub end: Offset,
}

/// The number of a place in the log a table of names keeps; a name the steps after the files made has the symbol that holds it, with
/// [`crate::cells::types::PlaceNumber::CROSS_PLACE`] set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlaceNumber(u32);

impl From<u32> for PlaceNumber {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<PlaceNumber> for u32 {
    fn from(value: PlaceNumber) -> Self {
        value.0
    }
}
/// Attach the checked place number representation.
pub(super) const fn wrap_place_number(value: WordHalf) -> PlaceNumber {
    PlaceNumber(value)
}

/// The hash of a name's text, which finds its symbol in an interner.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextHash(u64);

impl From<u64> for TextHash {
    fn from(value: u64) -> Self {
        Self(value)
    }
}
impl From<TextHash> for u64 {
    fn from(value: TextHash) -> Self {
        value.0
    }
}

/// The worker that made a piece of derived text, numbered from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorkerNumber(u32);

impl From<u32> for WorkerNumber {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<WorkerNumber> for u32 {
    fn from(value: WorkerNumber) -> Self {
        value.0
    }
}
/// Attach the checked worker number representation.
pub(super) const fn wrap_worker_number(value: WordHalf) -> WorkerNumber {
    WorkerNumber(value)
}

/// Conversion of every typed field of a declared row to its stored word.
#[derive(strum::IntoStaticStr)]
pub(super) enum EncodingPoint {
    /// Encode a complete relation row.
    #[strum(serialize = "relations.cells.encode-row")]
    Row,
}

/// Decodes the file id from its little-endian representation.
#[must_use = "use the decoded file id"]
pub const fn file_id_from_le_bytes(bytes: FileBytes) -> FileId {
    FileId(u32::from_le_bytes(bytes))
}
/// Decodes the integer from its little-endian representation.
#[must_use = "use the decoded integer"]
pub const fn integer_from_le_bytes(bytes: IntegerBytes) -> Integer {
    Integer(i64::from_le_bytes(bytes))
}
