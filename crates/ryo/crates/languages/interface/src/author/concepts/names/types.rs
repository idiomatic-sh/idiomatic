//! Marker type capturing the start of a composite name in derived storage.

use ryo_table::Count;

/// Opaque byte offset marking where a composite name being built starts in derived storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameStart(Count);

/// Wraps a `Count` offset into a `NameStart` for sibling `service.rs`.
pub(super) const fn wrap_name_start(offset: Count) -> NameStart {
    NameStart(offset)
}

/// Unwraps a `NameStart` into its underlying `Count` offset for sibling `service.rs`.
pub(super) const fn unwrap_name_start(start: NameStart) -> Count {
    start.0
}
