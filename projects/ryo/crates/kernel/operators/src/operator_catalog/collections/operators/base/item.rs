//! Base rows belong to the declared relation; the worker opens their provider on first demand.
use super::super::interface::OperatorsItem;
use super::types::BaseTable;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::InputShapes;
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
        Ok(<&Shape>::try_from(InputShapes(inputs))?.clone())
    }
    fn prepare(&self, inputs: &[&Shape]) -> Result<SelectedRecipe, OperatorFault> {
        // Worker binding may already have resolved the relation's single schema.
        if inputs.len() > 1 {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(SelectedRecipe::Ready(
            (self.name(), BoundOperation::Read).into(),
        ))
    }
}

impl<Owner: ObservationServicePort> BaseKernelServicePort for Owner {
    fn base_span(&self) -> impl Drop + '_ {
        self.operation_observer()
            .span(concat!(module_path!(), stringify!(::run)).into())
    }

    fn finish_base<T>(
        &self,
        slot: OnceCell<T>,
        rows: RowCount,
        mark: Count,
        temporaries: Count,
    ) -> Result<BaseTable<T>, OperatorFault> {
        let result = slot.into_inner().ok_or(OperatorFault::NotRun)?;
        Ok(if usize::from(temporaries) > usize::from(mark) {
            BaseTable::Promote(result)
        } else if usize::from(rows) == 0 {
            BaseTable::Empty
        } else {
            BaseTable::Lend(result)
        })
    }
}
