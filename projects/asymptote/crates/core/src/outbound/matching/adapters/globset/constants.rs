//! What the globset adapter says and its cache bound.

/// What joins the patterns a refusal names.
pub(super) const JOIN: &str = ", ";
/// Maximum number of distinct compiled pattern sets retained in [`super::types::CompiledSets`].
pub(super) const COMPILED_SETS: usize = 256;
