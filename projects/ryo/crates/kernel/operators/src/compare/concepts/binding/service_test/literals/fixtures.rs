//! Requests for literal and pattern compilation.
use crate::compare::types::{Function, LiteralText};

/// The work, if any, requested from the predicate compiler.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::compare::concepts::binding::service_test) enum CompilerRequest {
    Finished,
    Globs(Vec<LiteralText>),
    Literal(Function, LiteralText),
}
