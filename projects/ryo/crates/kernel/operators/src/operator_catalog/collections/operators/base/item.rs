//! Base rows belong to the declared relation; the worker opens their provider on first demand.
use super::super::interface::OperatorsItem;
use super::types::BaseWriter;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::types::BuiltStep;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::concepts::output_binding::interface::{
    BaseOutputServicePort, OutputPolicies,
};
use crate::operator_catalog::concepts::paired_columns::schema::InputShapes;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::FileBuffers;
use crate::run::types::{NodeTable, Publication, TableHandle};
use crate::steps::types::RelationInput;
use instrumentation::Instruments;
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
            BuiltStep::from((self.name(), BoundOperation::Read)).0,
        ))
    }
}

impl<I: Instruments, R, U> BaseOutputServicePort<OutputPolicies<I, BaseWriter, R, U>>
    for BaseWriter
{
    type Writer<'a, S>
        = BaseWriter<&'a I, FrameLoan<&'a mut FileBuffers<S>>>
    where
        OutputPolicies<I, BaseWriter, R, U>: 'a,
        S: Tables + 'a;
}

impl<I: Instruments, S: Tables> BaseKernelServicePort
    for BaseWriter<&I, FrameLoan<&mut FileBuffers<S>>>
{
    type Table = S::Table;
    fn finish_base(
        self,
        slot: OnceCell<S::Table>,
        rows: RowCount,
        mark: Count,
    ) -> Result<Publication<S::Table>, OperatorFault> {
        let Self(instruments, FrameLoan(buffers)) = self;
        instruments.measure(concat!(module_path!(), stringify!(::run)).into(), || {
            let result = slot.into_inner().ok_or(OperatorFault::NotRun)?;
            Ok(Publication(
                if buffers.scratch.temporaries.len() > usize::from(mark) {
                    drop(buffers.scratch.temporaries.pop());
                    buffers.store.publish_output(
                        crate::run::concepts::worker_output::types::WrittenTable::Materialized(
                            result,
                        ),
                    )
                } else if usize::from(rows) == 0 {
                    NodeTable::Empty
                } else {
                    NodeTable::Materialized(TableHandle::Lent(result))
                },
            ))
        })
    }
}

impl<'a, I, R, U, S: Tables>
    From<(
        &'a OutputPolicies<I, BaseWriter, R, U>,
        FrameLoan<&'a mut FileBuffers<S>>,
    )> for BaseWriter<&'a I, FrameLoan<&'a mut FileBuffers<S>>>
{
    fn from(
        (policies, buffers): (
            &'a OutputPolicies<I, BaseWriter, R, U>,
            FrameLoan<&'a mut FileBuffers<S>>,
        ),
    ) -> Self {
        Self(&policies.observer, buffers)
    }
}
