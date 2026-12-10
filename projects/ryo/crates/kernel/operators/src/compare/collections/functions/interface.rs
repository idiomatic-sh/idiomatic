//! The executable contract for a scalar function selected by the query.
use crate::compare::types::{BoundComparison, Function};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::OperatorsPoint;

/// A function that writes the spelling produced by a query call.
pub(crate) type WriteText = fn(
    &[ryo_symbols::TextBytes<'_>],
    &mut crate::compare::types::MadeText,
) -> Result<(), OperatorFault>;

/// The typed capability supplied by a predicate or a text-making function.
#[derive(Clone, Copy)]
pub(crate) enum FunctionOperation {
    /// Compile the right operand once before testing subjects.
    Predicate(fn(ryo_symbols::TextBytes<'_>) -> Result<BoundComparison, OperatorFault>),
    /// Write the evaluated arguments to the worker's scratch buffer.
    MakeText(WriteText),
}

/// Each query function supplies its own registration and implementation.
pub(crate) trait FunctionsItem {
    /// Typed identifier supplied by the lowered query.
    const NAME: Function;
    /// Capability used by this function's caller.
    const OPERATION: FunctionOperation;
    /// Point recorded when the caller binds this function.
    const POINT: OperatorsPoint;
}
