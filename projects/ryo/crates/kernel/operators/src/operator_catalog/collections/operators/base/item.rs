//! Base rows belong to the declared relation; the worker opens their provider on first demand.
use super::super::interface::OperatorsItem;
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
    fn prepare(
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
    /// Publish a base node result, promoting a freshly materialized temporary or lending an existing table.
    fn finish_base<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        slot: std::cell::OnceCell<S::Table>,
        rows: ryo_table::RowCount,
        mark: ryo_table::Count,
    ) -> Result<(), OperatorFault>
    where
        S: ryo_table::Tables,
    {
        use crate::run::service::publish;
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let Some(result) = slot.into_inner() else {
                    return Err(OperatorFault::NotRun);
                };
                if run.buffers.as_ref().temporaries.len() > usize::from(mark) {
                    drop(run.buffers.as_mut().temporaries.pop());
                    publish(run, result);
                } else if usize::from(rows) == 0 {
                    run.output = crate::run::types::NodeTable::Empty;
                } else {
                    run.output = crate::run::types::NodeTable::Materialized(
                        crate::run::types::TableHandle::Lent(result),
                    );
                }
                Ok(())
            })
    }
}
