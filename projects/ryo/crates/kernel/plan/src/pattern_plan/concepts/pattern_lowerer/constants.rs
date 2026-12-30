//! Structural lowerer limits and internal synthetic slot prefix.

/// Upper bound on exact set size (`in [...]`, `Tag`, `OpSpelling`) still treated as selective.
pub(super) const MAX_SELECTIVE_SET_LEN: usize = 64;

/// Prefix for compiler-synthesized `KeyOnly` capture slot labels.
pub(super) const KEY_SLOT_PREFIX: &str = "__key_slot_";
