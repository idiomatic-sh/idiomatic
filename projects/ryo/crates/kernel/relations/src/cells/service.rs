//! Encode and decode the typed table cells.

use super::types::{FileBytes, IntegerBytes};
use crate::cells::interface::Cells;
use crate::cells::types::{FileId, Flag, Integer, Locatedness, NodeId, Value};

use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Half, Offset, Position};
use ryo_tree::tree_read::types::ChildOrdinal;

/// The stateless codec for stored values and source locations.
#[derive(Clone, Copy, Debug, Default)]
pub struct CellsService;
impl Cells for CellsService {
    #[inline]
    fn to_bits(&self, value: Value) -> CellWord {
        encode(value)
    }
    #[inline]
    fn decode(&self, kind: CellKind, word: CellWord) -> Value {
        let raw = u64::from(word);
        let narrow = u32::try_from(raw).unwrap_or(u32::MAX);
        match kind {
            CellKind::Node => Value::Node(raw.into()),
            CellKind::Symbol => Value::Symbol(narrow.into()),
            CellKind::File => Value::File(narrow.into()),
            CellKind::Span => Value::Span(ByteSpan {
                start: Offset::from(u32::from(high(word))),
                end: Offset::from(u32::from(low(word))),
            }),
            CellKind::Number => Value::Number(raw.cast_signed().into()),
            CellKind::Flag => Value::Flag(if raw == 0 {
                Flag::Lowered
            } else {
                Flag::Raised
            }),
        }
    }
    fn node_id(&self, file: FileId, position: Position) -> NodeId {
        u64::from(joined(
            Half::from(u32::from(file)),
            Half::from(u32::from(position)),
        ))
        .into()
    }
    fn node_file(&self, node: NodeId) -> FileId {
        u32::from(high(u64::from(node).into())).into()
    }
    fn node_position(&self, node: NodeId) -> Position {
        u32::from(low(u64::from(node).into())).into()
    }
    fn diagnostic_id(&self, file: FileId, ordinal: ChildOrdinal) -> NodeId {
        self.node_id(
            file,
            Position::from(u32::from(NodeId::DIAGNOSTIC_BASE) + u32::from(ordinal)),
        )
    }
    fn location(&self, span: ByteSpan) -> Locatedness {
        if span == ByteSpan::NO_SPAN {
            Locatedness::Absent
        } else {
            Locatedness::Located
        }
    }
}
/// Encode the fixed table representation shared by public cells and typed rows.
#[inline]
pub(crate) fn encode(value: Value) -> CellWord {
    CellWord::from(match value {
        Value::Node(id) => u64::from(id),
        Value::Symbol(id) => u64::from(u32::from(id)),
        Value::Name(name) => u64::from(name.hash),
        Value::File(id) => u64::from(u32::from(id)),
        Value::Span(span) => {
            return joined(u32::from(span.start).into(), u32::from(span.end).into());
        }
        Value::Number(integer) => i64::from(integer).cast_unsigned(),
        Value::Flag(flag) => u64::from(flag == Flag::Raised),
    })
}

/// Pack the high and low words in their stored order.
fn joined(high: Half, low: Half) -> CellWord {
    ((u64::from(u32::from(high)) << 32_u32) | u64::from(u32::from(low))).into()
}
/// Read the high 32 bits.
fn high(word: CellWord) -> Half {
    u32::try_from(u64::from(word) >> 32_u32)
        .unwrap_or(u32::MAX)
        .into()
}
/// Read the low 32 bits.
fn low(word: CellWord) -> Half {
    u32::try_from(u64::from(word) & u64::from(u32::MAX))
        .unwrap_or(u32::MAX)
        .into()
}
/// Decodes the file id from its little-endian representation.
#[must_use = "use the decoded file id"]
pub const fn file_id_from_le_bytes(bytes: FileBytes) -> FileId {
    super::types::wrap_file_id(u32::from_le_bytes(bytes))
}
/// Decodes the integer from its little-endian representation.
#[must_use = "use the decoded integer"]
pub const fn integer_from_le_bytes(bytes: IntegerBytes) -> Integer {
    super::types::wrap_integer(i64::from_le_bytes(bytes))
}

impl PartialEq for crate::cells::types::Name {
    fn eq(&self, other: &Self) -> bool {
        let (left, right) = (self.hash, other.hash);
        left == right
    }
}

impl Eq for crate::cells::types::Name {}

impl PartialOrd for crate::cells::types::Name {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for crate::cells::types::Name {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let (left, right) = (self.hash, other.hash);
        left.cmp(&right)
    }
}

impl std::hash::Hash for crate::cells::types::Name {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        let hash = self.hash;
        hash.hash(state);
    }
}

impl core::fmt::Display for Integer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&i64::from(*self), f)
    }
}

impl core::fmt::Display for Flag {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&matches!(self, Self::Raised), f)
    }
}

use super::types::EncodingPoint;
impl From<EncodingPoint> for instrumentation::PointName {
    fn from(point: EncodingPoint) -> Self {
        Self::from(<&'static str>::from(point))
    }
}

/// Encode all cells of each typed relation row on the selected worker.
#[derive(Debug, Clone, Copy)]
pub struct RowEncoder<I> {
    /// Worker measurement capability.
    instruments: I,
}

impl<I: instrumentation::Instruments> RowEncoder<I> {
    /// Bind the worker's instruments once for its rows.
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: instrumentation::Instruments> super::interface::EncodeRow for RowEncoder<I> {
    #[inline]
    fn encode_row<R>(&self, row: R::Row) -> R::Words
    where
        R: crate::catalog::interface::RelationsItem,
        crate::catalog::types::CatalogMembership: From<[R; 0]>,
    {
        self.instruments
            .measure(EncodingPoint::Row.into(), || R::words(row))
    }
}

impl<C: Cells> super::interface::EncodeRow for C {
    #[inline]
    fn encode_row<R>(&self, row: R::Row) -> R::Words
    where
        R: crate::catalog::interface::RelationsItem,
        crate::catalog::types::CatalogMembership: From<[R; 0]>,
    {
        R::words(row)
    }
}

impl NodeId {
    /// First position reserved for diagnostic nodes within a file.
    pub const DIAGNOSTIC_BASE: Position = Position(0x8000_0000_u32);
}

impl super::types::PlaceNumber {
    /// High bit of the place of a derived name.
    pub const CROSS_PLACE: Self = super::types::wrap_place_number(1 << 31);
}

impl super::types::WorkerNumber {
    /// Project worker that owns derived names.
    pub const CROSS_FILE: Self = super::types::wrap_worker_number(u32::MAX);
}

impl FileId {
    /// The missing file identifier.
    pub const NO_FILE: Self = super::types::wrap_file_id(u32::MAX);
}
