//! Base rows belong to the declared relation; the worker opens their provider on first demand.
use super::super::interface::OperatorsItem;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::{OperatorFault, OperatorName, RelationInput};

use ryo_symbols::Intern;
use ryo_table::Shape;

/// Operations on an authored base relation.
#[derive(Clone, Debug)]
pub(crate) struct Base;
impl OperatorsItem for Base {
    type Arguments = RelationInput;
    const NAME: OperatorName = OperatorName::Base;
    fn inputs(&self, _: &RelationInput) -> StepInputs {
        StepInputs(Vec::new())
    }
    fn shape(&self, _: &RelationInput, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        Ok(inputs.primary()?.clone())
    }
    fn prepare(
        &self,
        _: &RelationInput,
        _: &[&Shape],
        _: &mut impl Intern,
    ) -> Result<BoundOperation, OperatorFault> {
        Ok(BoundOperation::Read)
    }
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::BaseKernel for Owner
{
    /// Publish a ready base table according to its ownership and row count.
    fn finish_base<T>(
        &self,
        slot: std::cell::OnceCell<T>,
        rows: ryo_table::RowCount,
        mark: ryo_table::Count,
        temporaries: ryo_table::Count,
        publish: impl FnOnce(super::types::BaseTable<T>),
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use super::types::BaseTable;
                let Some(result) = slot.into_inner() else {
                    return Err(OperatorFault::NotRun);
                };
                publish(if usize::from(temporaries) > usize::from(mark) {
                    BaseTable::Promote(result)
                } else if usize::from(rows) == 0 {
                    BaseTable::Empty
                } else {
                    BaseTable::Lend(result)
                });
                Ok(())
            })
    }
}
