pub mod binding;
pub mod binding_words;
/// Bind a caller-selected evaluator to an active file.
pub mod evaluation_binding;
pub mod expression_binding;
pub mod glob_compiler;
pub mod glob_matching;
/// Pattern data for prepared comparisons.
pub mod glob_pattern;
pub(crate) mod row_evaluation;
pub(crate) mod scalar_dispatch;
/// Evaluate prepared scalar operations.
pub mod scalar_evaluation;
pub(crate) mod scalar_literals;
pub(crate) mod scalar_values;
/// Access the current dictionary and file path.
pub mod scalar_words;
/// Select the worker that opens scalar file sessions.
pub mod scalar_worker;
