//! The number of rows in a table.

/// The number of rows in a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowCount(usize);

impl From<usize> for RowCount {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<RowCount> for usize {
    fn from(value: RowCount) -> Self {
        value.0
    }
}
