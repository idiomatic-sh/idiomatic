//! Shared capacity ceilings, safety budgets, and encoding tables for Stage-2 execution.

/// Lowercase hexadecimal digit table for fixed-width natural-key length prefixes.
pub(super) const HEX_CHARS: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
];

/// High-water capacity cap for reusable expression evaluation scratch buffers.
pub(super) const EVAL_WORK_RETAIN_CAP: usize = 64_usize;

/// High-water capacity cap for reusable join probe-slot scratch buffers.
pub(super) const PROBE_SLOTS_RETAIN_CAP: usize = 256_usize;

/// Upper bound on initial cell capacity reserved for a `TupleBatch` prior to filtering.
pub(super) const INITIAL_TUPLE_BATCH_CELL_CAP: usize = 4_096_usize;

/// Default maximum multi-row bucket candidate probe evaluations allowed per clause execution.
pub(super) const DEFAULT_MAX_BUCKET_PROBES: usize = 65_536_usize;

/// Default maximum bucket probe evaluations permitted for any single repeated join key in one step.
pub(super) const DEFAULT_MAX_KEY_BUCKET_PROBES: usize = 8_192_usize;

/// Default maximum surviving intermediate joined row tuples allowed per join step.
pub(super) const DEFAULT_MAX_INTERMEDIATE_ROWS: usize = 32_768_usize;
