//! Marker type capturing the start of a composite name in derived storage.

use ryo_table::table::types::Count;

/// Opaque byte offset marking where a composite name being built starts in derived storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameStart(pub(super) Count);
