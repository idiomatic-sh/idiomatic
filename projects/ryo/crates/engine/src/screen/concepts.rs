//! Internal sub-concepts of file screening.

pub mod clauses;
pub(crate) mod column_mapping;
pub(crate) mod combine_precision;
pub(crate) mod compact;
pub mod compile;
pub mod cost;
pub(crate) mod distinct_words;
pub mod evaluate;
pub(crate) mod evaluate_need;
pub mod exact;
pub(crate) mod fact_words;
pub(crate) mod file_cache;
pub(crate) mod literal_positions;
pub(crate) mod patterns;
pub(crate) mod position_set;
pub(crate) mod probe;
pub(crate) mod roots;
pub(crate) mod rule_clauses;
pub(crate) mod tag_probe;
pub(crate) mod witness_scratch;
