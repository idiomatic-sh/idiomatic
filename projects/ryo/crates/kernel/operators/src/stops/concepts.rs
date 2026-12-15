//! Internal sub-concepts supporting static stop evaluation.

/// Check a requested node before demanding upstream rows.
pub mod decision;
pub(super) mod sets;
