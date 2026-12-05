//! The number of rows consumed at a point.

/// The number of rows consumed at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsIn(u64);

impl From<u64> for RowsIn {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<RowsIn> for u64 {
    fn from(value: RowsIn) -> Self {
        value.0
    }
}
