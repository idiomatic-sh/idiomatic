//! The number of rows produced at a point.

/// The number of rows produced at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsOut(u64);

impl From<u64> for RowsOut {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<RowsOut> for u64 {
    fn from(value: RowsOut) -> Self {
        value.0
    }
}
