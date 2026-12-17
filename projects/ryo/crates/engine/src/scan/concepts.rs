//! Sub-concepts of per-file scanning.

pub mod catalog_snapshot;
pub mod crossing_origins;
pub mod demand;
pub mod evaluation;
pub mod fact_access;
pub mod file_inputs;
pub mod file_lend;
pub mod file_relations;
pub mod file_visit;
pub mod outcomes;
pub(crate) mod rule_dispatch;
pub mod rule_eval;
pub mod screening_pass;
pub mod upfront_fill;
pub mod word_projection;
