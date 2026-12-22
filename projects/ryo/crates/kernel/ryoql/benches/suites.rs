//! Source admission fixtures, replay and operation prices.
pub(crate) mod check;
pub(crate) mod checking;
pub(crate) mod expanding;
pub(crate) mod fragment_binding;
pub(crate) mod kind_conditions;
pub(crate) mod linking;
pub(crate) mod observation_inputs;
pub(crate) mod operation_shapes;
pub(crate) mod parse;
pub(crate) mod program;
pub(crate) mod program_line;
pub(crate) mod program_text;
pub(crate) mod query_syntax;
pub(crate) mod query_tokens;
pub(crate) mod remapping;
pub(crate) mod rooting;
pub(crate) mod ryo_ql_syntax;
pub(crate) mod validation;

/// Replay the structural pattern operation.
pub(crate) mod pattern;
