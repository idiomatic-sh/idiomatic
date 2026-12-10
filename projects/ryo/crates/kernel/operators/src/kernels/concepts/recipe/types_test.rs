//! Verify prepared step wrapper conversions.
use super::types::{BoundOperation, PreparedStep, RecipeScope, StepRecipe};
use crate::operator_catalog::concepts::name::types::OperatorName;

#[test]
fn wraps_and_borrows_step_recipe() {
    let mut step = PreparedStep::from(StepRecipe {
        name: OperatorName::Base,
        data: BoundOperation::Read,
        scope: RecipeScope::Graph,
    });
    assert_eq!(step.as_ref().name, OperatorName::Base);
    step.as_mut().scope = RecipeScope::Worker;
    assert_eq!(step.as_ref().scope, RecipeScope::Worker);
}
