pub mod binding;
pub mod binding_words;
/// Bind a caller-selected evaluator to an active file.
pub mod evaluation_binding;
pub mod expression_binding;
pub mod glob_compiler;
pub mod glob_matching;
/// Pattern data for prepared comparisons.
pub mod glob_pattern;
pub(crate) mod kernel_binding;
pub(crate) mod row_evaluation;
/// Scalar bindings used by evaluators.
pub mod scalar_bindings;
pub(crate) mod scalar_dispatch;
/// Evaluate prepared scalar operations.
pub mod scalar_evaluation;
pub(crate) mod scalar_literals;
/// Caller-selected scalar operations.
pub mod scalar_selection;
pub(crate) mod scalar_values;
/// Access the current dictionary and file path.
pub mod scalar_words;
