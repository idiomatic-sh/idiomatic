//! Base rows belong to the declared relation; the worker opens their provider on first demand.
use super::super::interface::OperatorsItem;
use super::types::BaseTable;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::service as columns;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorName, SelectedRecipe};
use crate::steps::types::RelationInput;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, RowCount};
use std::cell::OnceCell;

/// Operations on an authored base relation.
#[derive(Clone, Debug)]
pub(super) struct BaseItem<'a>(pub(super) &'a RelationInput);

/// A relation is supplied directly by the caller and consumes no upstream steps.
fn inputs(_: RelationInput) -> StepInputs {
    StepInputs(Vec::new())
}

impl OperatorsItem for BaseItem<'_> {
    const NAME: OperatorName = OperatorName::Base;
    fn name(&self) -> OperatorName {
        Self::NAME
    }
    fn inputs(&self) -> StepInputs {
        inputs(*self.0)
    }
    fn shape(&self, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        Ok(columns::first(inputs)?.clone())
    }
    fn prepare(&self, _: &[&Shape]) -> Result<SelectedRecipe, OperatorFault> {
        Ok(SelectedRecipe::Ready(
            crate::kernels::concepts::select::service::wrap_step(self.name(), BoundOperation::Read),
        ))
    }
}

impl<Owner: ObservationServicePort> BaseKernelServicePort for Owner {
    /// Publish a ready base table according to its ownership and row count.
    fn finish_base<T>(
        &self,
        slot: OnceCell<T>,
        rows: RowCount,
        mark: Count,
        temporaries: Count,
        publish: impl FnOnce(BaseTable<T>),
    ) -> Result<(), OperatorFault> {
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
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
