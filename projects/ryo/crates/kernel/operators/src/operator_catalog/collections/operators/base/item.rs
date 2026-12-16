//! Base rows belong to the declared relation; the worker opens their provider on first demand.
use super::super::interface::OperatorsItem;
use super::types::BaseWriter;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::concepts::paired_columns::schema::InputShapes;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::{FileBuffers, NodeTable, Publication, TableHandle};
use crate::steps::types::RelationInput;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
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

impl<Owner: ObservationServicePort, S: Tables> BaseKernelServicePort for BaseWriter<'_, Owner, S> {
    type Table = S::Table;
    fn finish_base(
        self,
        slot: OnceCell<S::Table>,
        rows: RowCount,
        mark: Count,
    ) -> Result<Publication<S::Table>, OperatorFault> {
        let Self(owner, buffers) = self;
        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let result = slot.into_inner().ok_or(OperatorFault::NotRun)?;
                Ok(Publication(
                    if buffers.scratch.temporaries.len() > usize::from(mark) {
                        drop(buffers.scratch.temporaries.pop());
                        buffers.store.publish_output(Some(result))
                    } else if usize::from(rows) == 0 {
                        NodeTable::Empty
                    } else {
                        NodeTable::Materialized(TableHandle::Lent(result))
                    },
                ))
            },
        )
    }
}

impl<'a, Owner, S: Tables> From<(&'a Owner, &'a mut FileBuffers<S>)> for BaseWriter<'a, Owner, S> {
    fn from((owner, buffers): (&'a Owner, &'a mut FileBuffers<S>)) -> Self {
        Self(owner, buffers)
    }
}
