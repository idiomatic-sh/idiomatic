//! Counters for the document's key index.

/// Number of slots before releasing the document.
pub(crate) const OCCUPIED_SLOTS: &str = "occupied_slots";
/// Number of slots retained after clearing.
pub(crate) const REMAINING_SLOTS: &str = "remaining_slots";
