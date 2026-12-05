//! The word identifying an index posting.

/// The word identifying an index posting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IndexKey(u64);

impl From<u64> for IndexKey {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<IndexKey> for u64 {
    fn from(value: IndexKey) -> Self {
        value.0
    }
}
