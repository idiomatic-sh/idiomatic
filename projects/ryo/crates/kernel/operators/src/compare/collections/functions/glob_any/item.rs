//! Bind the glob alternatives for this scalar function.
use super::super::interface::{FunctionOperation, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate};

/// The scalar implementation registered for this function.
pub(crate) struct GlobAnyItem;
impl FunctionsItem for GlobAnyItem {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::GlobAny;
    const OPERATION: FunctionOperation = FunctionOperation::Predicate(|right| {
        Ok(BoundComparison::from(BoundPredicate::Globs(
            crate::compare::concepts::glob_matching::service::bind([
                crate::compare::concepts::glob_pattern::types::GlobText(&String::from_utf8_lossy(
                    right.into(),
                )),
            ]),
        )))
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::GLOB_ANY;
}
