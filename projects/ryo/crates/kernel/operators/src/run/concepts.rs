/// Publication of completed node tables.
pub mod evaluate;
pub(crate) mod inputs;
pub(crate) mod native_keyed;
pub(crate) mod native_tables;
pub(crate) mod prefix_eval;
pub(crate) mod prefix_match;
pub(crate) mod prefix_materialize;
pub(crate) mod prefix_pattern_eval;
pub(crate) mod prefix_pattern_walk;
pub(crate) mod prefix_union;
pub(crate) mod resources;
pub(crate) mod row_groups;
/// Select recursive producer execution.
pub mod run_driver;
pub(crate) mod writers;
