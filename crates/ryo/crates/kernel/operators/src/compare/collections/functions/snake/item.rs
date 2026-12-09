//! Snake text construction for query expressions.
use heck::ToSnakeCase as _;
/// Transform one spelling using the same Unicode-aware case rules as the source evaluator.
pub(crate) fn make(
    value: crate::compare::types::ScalarText<'_>,
) -> crate::compare::types::LiteralText {
    value.0.to_snake_case().into()
}

use super::super::interface::{FunctionOperation, FunctionsItem};

/// The scalar implementation registered for this function.
pub(crate) struct SnakeItem;
impl FunctionsItem for SnakeItem {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::Snake;
    const OPERATION: FunctionOperation = FunctionOperation::MakeText(|operands, scratch| {
        let [value] = operands else {
            return Err(crate::operator_catalog::errors::OperatorFault::WrongBinding);
        };
        scratch.0 = String::from(make(crate::compare::types::ScalarText(
            &String::from_utf8_lossy((*value).into()),
        )))
        .into_bytes();
        Ok(())
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::SNAKE;
}
