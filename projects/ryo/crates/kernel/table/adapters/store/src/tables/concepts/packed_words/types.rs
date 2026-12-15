//! Compact column word encodings and stable column identities for packed transport blocks.

use ryo_table::table::types::CellWord;

/// Random 128-bit origin tag scoping monotonic sequence numbers without global state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct OriginId(pub u128);

/// Monotonic sequence number within an `OriginId` or `RoomId`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SequenceNumber(pub u64);

/// Stable domain identifier minted once per stored packed column so shared `Arc`s compare in O(1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WordsId {
    /// Per-room or per-interner 128-bit random origin tag.
    pub origin: OriginId,
    /// Monotonic sequence number within `origin`.
    pub seq: SequenceNumber,
}

/// 1-byte delta from a column's minimum word (`1` byte per row).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ByteDelta(pub u8);

/// 2-byte delta from a column's minimum word (`2` bytes per row).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShortDelta(pub u16);

/// 4-byte delta from a column's minimum word (`4` bytes per row).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct IntDelta(pub u32);

/// A single column's compact word encoding. Every variant decodes to exact canonical 64-bit words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Words {
    /// Every row in the column holds the same word (`0` payload bytes).
    Constant(CellWord),
    /// Row `i` holds `base + i` (`0` payload bytes).
    Sequence(CellWord),
    /// Row `i` holds `base + u64::from(deltas[i].0)` (`1` byte per row).
    Byte(CellWord, Box<[ByteDelta]>),
    /// Row `i` holds `base + u64::from(deltas[i].0)` (`2` bytes per row).
    Short(CellWord, Box<[ShortDelta]>),
    /// Row `i` holds `base + u64::from(deltas[i].0)` (`4` bytes per row).
    Int(CellWord, Box<[IntDelta]>),
    /// Full-width 64-bit words (`8` bytes per row); adopts exact-capacity `Vec<CellWord>` without copying.
    Full(Box<[CellWord]>),
}

/// One immutable packed column pairing its compact `Words` encoding with a stable `WordsId`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoredWords {
    /// Stable domain identifier preserved whenever this `Arc<StoredWords>` is shared across blocks.
    pub id: WordsId,
    /// Compact word encoding for this column's cells.
    pub words: Words,
}

use ryo_table::table::types::{RowCount, RowNumber};
/// Address of one cell within a packed column.
pub(crate) struct PackedCell<'a>(pub &'a Words, pub RowNumber);
/// Consecutive prefix of a packed column to append to an output buffer.
pub(crate) struct PackedPrefix<'a>(pub &'a Words, pub RowCount);
