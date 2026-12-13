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
    scalar_operation!(Patterns(|functions, input| {
        use super::super::interface::PredicateInput;
        use crate::compare::concepts::glob_matching::interface::GlobBinding as _;
        use crate::compare::concepts::glob_pattern::types::GlobText;
        let compiled = match input {
            PredicateInput::Single(right) => {
                functions.compile_globs([GlobText(&String::from_utf8_lossy(right.into()))])
            }
            PredicateInput::Alternatives(patterns) => {
                functions.compile_globs(patterns.iter().map(|pattern| GlobText(pattern.as_ref())))
            }
        };
        Ok(BoundComparison::from(BoundPredicate::Globs(compiled)))
    }));
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::GLOB_ANY;
}
