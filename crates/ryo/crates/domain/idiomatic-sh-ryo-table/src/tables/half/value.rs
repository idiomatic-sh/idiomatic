//! One half of a cell word.

/// One half of a cell word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Half(u32);

impl From<u32> for Half {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<Half> for u32 {
    fn from(value: Half) -> Self {
        value.0
    }
}
