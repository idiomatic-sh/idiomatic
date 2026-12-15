//! Replay suite index for `ryo_engine`.

/// Completeness policy for missing operator inputs.
pub(crate) mod completeness;
/// Cross-file replay and synthetic growth benchmark.
pub(crate) mod cross_file;
/// Unbounded per-rule admission during a cross-file run.
pub(crate) mod rule_budget;
/// Per-file scan replay and synthetic growth benchmark.
pub(crate) mod scan;
/// Two-pass screen replay and synthetic growth benchmark.
pub(crate) mod screen;
