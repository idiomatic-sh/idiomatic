//! One cell word interpreted according to its column kind.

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
