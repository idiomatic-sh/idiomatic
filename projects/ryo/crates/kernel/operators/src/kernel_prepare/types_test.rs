//! Preparing a step preserves the identity and order of the bound columns.
use super::types::PreparedStep;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::operator_catalog::types::OperatorName;

#[test]
fn borrowing_the_step_keeps_the_prepared_column_mapping() {
    let columns: Box<[_]> = Box::from([2.into(), 0.into(), 1.into()]);
    let original = columns.as_ptr();
    let step = PreparedStep(StepRecipe {
        name: OperatorName::Union,
        data: BoundOperation::Columns(columns),
        scope: RecipeScope::Graph,
    });
    let BoundOperation::Columns(mapping) = &step.as_ref().data else {
        panic!("expected the original column mapping");
    };
    assert_eq!(mapping.as_ref(), &[2.into(), 0.into(), 1.into()]);
    assert_eq!(mapping.as_ptr(), original);
}
