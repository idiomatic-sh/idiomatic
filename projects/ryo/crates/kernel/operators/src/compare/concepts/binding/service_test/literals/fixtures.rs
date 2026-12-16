//! Requests for literal and pattern compilation.
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Function, LiteralText};
use crate::operator_catalog::errors::OperatorFault;

/// The work, if any, requested from the predicate compiler.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::compare::concepts::binding::service_test) enum CompilerRequest {
    /// The constant, projected width and pending admission fault of a finished selection.
    Completed {
        value: Option<ScalarCell>,
        width: Option<usize>,
        admission: Option<OperatorFault>,
    },
    Globs(Vec<LiteralText>),
    Literal(Function, LiteralText),
}
