pub(crate) mod binding;
pub(crate) mod binding_words;
pub(crate) mod evaluation_binding;
pub(crate) mod expression_binding;
pub(crate) mod glob_compiler;
pub(crate) mod glob_matching;
/// Pattern data for prepared comparisons.
pub mod glob_pattern;
pub(crate) mod kernel_binding;
/// Scalar bindings used by evaluators.
pub mod scalar_bindings;
pub(crate) mod scalar_dispatch;
pub(crate) mod scalar_evaluation;
pub(crate) mod scalar_literals;
/// Caller-selected scalar operations.
pub mod scalar_selection;
pub(crate) mod scalar_words;
