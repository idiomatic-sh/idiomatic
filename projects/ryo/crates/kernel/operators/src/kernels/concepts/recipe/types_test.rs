//! Verify prepared step wrapper conversions.
use super::types::BoundOperation;
use super::types::RecipeScope;
use super::types::StepRecipe;
use crate::kernel_prepare::types::PreparedStep;
use crate::operator_catalog::types::OperatorName;

#[test]
fn wraps_and_borrows_step_recipe() {
    let mut step = PreparedStep(StepRecipe {
        name: OperatorName::Base,
        data: BoundOperation::Read,
        scope: RecipeScope::Graph,
    });
    assert_eq!(step.as_ref().name, OperatorName::Base);
    step.0.scope = RecipeScope::Worker;
    assert_eq!(step.as_ref().scope, RecipeScope::Worker);
}
