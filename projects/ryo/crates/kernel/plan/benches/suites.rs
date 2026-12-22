//! Plan lowering replay suites and operation growth benchmarks.

pub(crate) mod arguments;
pub(crate) mod expansion;
pub(crate) mod kind_check;
pub(crate) mod lower;
pub(crate) mod operators;
pub(crate) mod parsers;
pub(crate) mod partition;
pub(crate) mod passes;
pub(crate) mod text_ops;
pub(crate) mod typing;
pub(crate) mod typing_sessions;

pub(crate) mod statement_typing;

/// Replay the structural pattern plan operation.
pub(crate) mod pattern_plan;
