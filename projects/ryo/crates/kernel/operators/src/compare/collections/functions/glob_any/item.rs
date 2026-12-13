//! Bind the glob alternatives for this scalar function.
use super::super::interface::FunctionsItem;
use crate::compare::types::{BoundComparison, BoundPredicate};

/// The scalar implementation registered for this function.
#[derive(Clone, Debug)]
pub(crate) struct GlobAnyItem;
impl FunctionsItem for GlobAnyItem {
    const MODE: super::super::interface::PredicateMode =
        super::super::interface::PredicateMode::Patterns;
    const NAME: crate::compare::types::Function = crate::compare::types::Function::GlobAny;
    scalar_operation!(Predicate(|functions, right| {
        use crate::compare::concepts::glob_matching::interface::GlobBinding as _;
        Ok(BoundComparison::from(BoundPredicate::Globs(
            functions.compile_globs([crate::compare::concepts::glob_pattern::types::GlobText(
                &String::from_utf8_lossy(right.into()),
            )]),
        )))
    }));
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::GLOB_ANY;
}
