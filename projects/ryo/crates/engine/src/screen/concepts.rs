//! Internal sub-concepts of file screening.

pub mod clauses;
pub mod column_mapping;
pub mod compact;
pub mod compile;
pub mod cost;
pub mod exact;
pub mod fact_words;
pub mod probe;
pub mod roots;
pub mod rule_clauses;
pub mod screen_cleanup;
pub mod witness_run;
pub mod word_patterns;

pub mod clause_binding;
mod clause_evaluation;
mod witness_evaluation;
mod witness_policies;
