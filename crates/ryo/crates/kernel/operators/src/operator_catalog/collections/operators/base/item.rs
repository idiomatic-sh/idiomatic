//! Base rows belong to the declared relation; the worker opens their provider on first demand.
use super::super::interface::OperatorsItem;
use crate::compare::concepts::binding::interface::ScalarCompare;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::first;
use crate::{OperatorFault, OperatorName, RelationInput};

use ryo_symbols::Intern;
use ryo_table::Shape;

/// Operations on an authored base relation.
pub(crate) struct Base;
impl OperatorsItem for Base {
    type Arguments = RelationInput;
    const NAME: OperatorName = OperatorName::Base;
    fn inputs(_: &RelationInput) -> StepInputs {
        StepInputs(Vec::new())
    }
    fn shape(_: &RelationInput, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        Ok(first(inputs)?.clone())
    }
    fn prepare<C>(
        _: &RelationInput,
        _: &[&Shape],
        _: &C,
        _: &mut impl Intern,
    ) -> Result<BoundOperation, OperatorFault>
    where
        C: ScalarCompare,
    {
        Ok(BoundOperation::Read)
    }
}
