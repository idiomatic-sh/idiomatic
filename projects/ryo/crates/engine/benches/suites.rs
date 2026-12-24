//! Replay suite index for `ryo_engine`.

/// Publish rows from a captured source path and symbol.
pub(crate) mod answers;
/// Completeness policy for missing operator inputs.
pub(crate) mod completeness;
/// Cross-file replay and synthetic growth benchmark.
pub(crate) mod cross_file;
/// Per-file demand resolution replay.
pub(crate) mod demand;
/// Production-only direct tree walk replay.
pub(crate) mod direct_walk;
/// Per-file lending worker opening replay.
pub(crate) mod file_lend;
/// Per-file read and parse visit replay.
pub(crate) mod file_visit;
/// Unbounded per-rule admission during a cross-file run.
pub(crate) mod rule_budget;
/// Per-file scan replay and synthetic growth benchmark.
pub(crate) mod scan;
/// Two-pass screen replay and synthetic growth benchmark.
pub(crate) mod screen;
/// Interleaved cross-file shard spreading replay.
pub(crate) mod shard_spread;

/// Replay the structural pack compile operation.
pub(crate) mod pack_compile;

/// Replay the structural anchor match operation.
pub(crate) mod anchor_match;

/// Replay the structural shared flow operation.
pub(crate) mod shared_flow;
