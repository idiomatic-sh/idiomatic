pub(crate) mod fact_reader;
pub(in crate::run) mod fill_accounting;
pub(crate) mod frame_access;
pub(crate) mod frame_accounting;
pub(crate) mod frame_storage;
pub mod group_keys;
pub mod input_reader;
pub(crate) mod input_store;
pub mod inputs;
pub mod native_keyed;
pub mod native_probe;
pub mod native_rows;
pub mod native_tables;
/// Publication of completed node tables.
pub mod node_publication;
pub(in crate::run) mod prefix_epoch;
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
pub mod publication_session;
pub mod recipe_session;
pub(crate) mod request_seed;
pub mod row_groups;
/// Finalize a scoped output once for publication or disposal.
pub mod worker_output;
pub mod worker_recipe;
pub(crate) mod writer_store;
pub mod writers;
