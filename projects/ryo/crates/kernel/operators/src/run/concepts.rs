/// Publication of completed node tables.
pub mod evaluate;
pub(crate) mod frame_access;
pub(crate) mod frame_accounting;
pub(crate) mod inputs;
pub(crate) mod native_keyed;
pub(crate) mod native_tables;
/// Run an active prefix scan.
pub mod prefix_eval;
/// Match tree nodes and choose pattern anchors.
pub mod prefix_match;
/// Project prefix matches into worker tables.
pub mod prefix_materialize;
/// Evaluate deferred tree patterns.
pub mod prefix_pattern_eval;
/// Walk pattern axes and validate spans.
pub mod prefix_pattern_walk;
/// Combine syntax alternatives.
pub mod prefix_union;
pub(crate) mod row_groups;
/// Select recursive producer execution.
pub mod run_driver;
pub(crate) mod writers;
