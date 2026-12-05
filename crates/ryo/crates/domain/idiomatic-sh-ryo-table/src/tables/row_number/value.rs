//! The ordinal of a table row.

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
