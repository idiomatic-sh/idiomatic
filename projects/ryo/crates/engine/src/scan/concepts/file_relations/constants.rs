//! Measurements for translating language words into worker-local table slots.
/// Build the translation for one filled table.
pub(super) const POINT_MAP: &[u8] = b"engine.file_relations.snapshot";
/// Install a map on the validated slot exactly once.
pub(super) const POINT_BIND: &[u8] = b"engine.file_relations.bind";
