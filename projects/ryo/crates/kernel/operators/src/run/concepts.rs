/// Publication of completed node tables.
pub mod evaluate;
/// Bound file execution and prefix decisions.
pub mod file_run;
pub(crate) mod frame_accounting;
pub(in crate::run) mod frame_storage;
pub mod inputs;
pub mod native_keyed;
pub mod native_tables;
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
pub mod row_groups;
/// Finalize a scoped output once for publication or disposal.
pub mod worker_output;
pub(crate) mod worker_recipe;
pub(crate) mod writer_store;
pub mod writers;
