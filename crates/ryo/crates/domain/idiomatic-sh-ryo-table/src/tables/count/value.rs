//! A count of logical items.

/// A count of logical items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Count(usize);

impl From<usize> for Count {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<Count> for usize {
    fn from(value: Count) -> Self {
        value.0
    }
}

impl Count {
    /// Constructs the value from its little-endian encoding.
    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; size_of::<usize>()]) -> Self {
        Self(usize::from_le_bytes(bytes))
    }
}
