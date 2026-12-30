//! Profiling point names and slab retention bounds for `walk_runner`.

/// Profiling point recorded for whole-file pre-screening before syntax tree opening.
pub(super) const POINT_SCREEN_FILE: &[u8] = b"walk_runner.screen_file";
/// Profiling point recorded when storing a parser syntax diagnostic span.
pub(super) const POINT_SYNTAX_DIAGNOSTIC: &[u8] = b"walk_runner.syntax_diagnostic";
/// Profiling point recorded for rejected-file lexical pass execution.
pub(super) const POINT_LEXICAL_READER: &[u8] = b"walk_runner.lexical_reader";
/// Profiling point recorded for live syntax tree walk execution via `WalkRunnerWalkReader`.
pub(super) const POINT_WALK_READER: &[u8] = b"walk_runner.walk_reader";
/// Profiling point recorded for direct live syntax tree walk execution via `WalkRunnerTreeReader`.
pub(super) const POINT_TREE_READER: &[u8] = b"walk_runner.tree_reader";

/// Maximum retained capacity for recycled `HitSlab::headers` across files on a worker.
pub(super) const HIT_HEADERS_RETAIN_CAP: usize = 2_048;
/// Maximum retained capacity for recycled `HitSlab::bindings` across passes in one file.
pub(super) const HIT_BINDINGS_RETAIN_CAP: usize = 4_096;
/// Maximum retained capacity for recycled `HitSlab::anc_counts` across files on a worker.
pub(super) const HIT_ANC_RETAIN_CAP: usize = 2_048;
