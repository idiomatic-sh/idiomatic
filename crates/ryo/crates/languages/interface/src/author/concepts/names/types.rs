//! Marker type capturing the start of a composite name in derived storage.

use ryo_table::Count;

/// Opaque byte offset marking where a composite name being built starts in derived storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameStart(Count);

impl NameStart {
    /// Wraps a derived buffer length as a `NameStart`.
    #[inline]
    pub(super) const fn from_count(offset: Count) -> Self {
        Self(offset)
    }

    /// Extracts the underlying byte offset as a `Count`.
    #[inline]
    pub(super) const fn as_count(self) -> Count {
        self.0
    }
}
