//! Named constants and instrumentation point labels for `decision_dag`.

/// Instrumentation point for per-file decision DAG initialization.
pub(super) const POINT_RESET_FILE: &str =
    "ryo_operators::direct_match::concepts::decision_dag::service.reset_file";

/// Inline capacity of `TrieFrameStack` before spilling to heap overflow.
pub(super) const INLINE_STACK_CAP: usize = 8;

/// Maximum retained overflow capacity of `TrieFrameStack` after resetting.
pub(super) const OVERFLOW_STACK_RETAIN_CAP: usize = 32;

/// Maximum span length scanned inline for leaf needle gates.
pub(super) const MAX_INLINE_NEEDLE_SPAN: usize = 2048;

/// Maximum span length scanned inline for `SplitKey::HasByte`.
pub(super) const MAX_TRIE_BYTE_SCAN: usize = 4096;
