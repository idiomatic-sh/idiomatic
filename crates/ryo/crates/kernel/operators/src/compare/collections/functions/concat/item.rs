//! Concat text construction for query expressions.
/// Join the original bytes of all operands in the worker's reused scratch.
pub(crate) fn make<'a>(
    parts: impl Iterator<Item = ryo_symbols::TextBytes<'a>>,
    scratch: &mut crate::compare::types::MadeText,
) {
    scratch.0.clear();
    for part in parts {
        scratch.0.extend_from_slice(part.into());
    }
}

use super::super::interface::{FunctionOperation, FunctionsItem};

/// The scalar implementation registered for this function.
pub(crate) struct ConcatItem;
impl FunctionsItem for ConcatItem {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::Concat;
    const OPERATION: FunctionOperation = FunctionOperation::MakeText(|operands, scratch| {
        make(operands.iter().copied(), scratch);
        Ok(())
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::CONCAT;
}
