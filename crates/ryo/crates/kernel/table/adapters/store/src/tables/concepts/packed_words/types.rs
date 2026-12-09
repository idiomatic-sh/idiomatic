//! Compact column word encodings for packed transport blocks.

use ryo_table::CellWord;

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
