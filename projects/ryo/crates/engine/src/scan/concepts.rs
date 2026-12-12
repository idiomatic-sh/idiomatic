//! Sub-concepts of per-file scanning.

pub mod answers;
pub mod completeness;
pub mod crossing_origins;
pub(crate) mod demand;
pub(crate) mod evaluation;
pub mod fact_access;
pub mod file_inputs;
pub mod file_lend;
pub mod file_relations;
pub mod file_visit;
pub mod outcomes;
pub(crate) mod rule_dispatch;
pub(crate) mod rule_eval;
pub mod screening_pass;
pub(crate) mod upfront_fill;
pub(crate) mod word_projection;
