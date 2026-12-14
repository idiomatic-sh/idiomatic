//! Catalog operations and row dispatch for select.
use super::types::SelectArguments;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SelectArguments) -> StepInputs {
    StepInputs(arguments.sources.iter().map(|source| source.step).collect())
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SelectArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    crate::operator_catalog::concepts::select_execution::service::projected(arguments, shapes)
}

item!(SelectItem, Select, SelectArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::SelectKernel for Owner
{
    /// Skip an empty product or execute the worker's bound candidate scan.
    fn select_rows<T>(
        &self,
        inputs: &[T],
        scan: impl FnOnce() -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>
    where
        T: ryo_table::TableRead,
    {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                if inputs.iter().any(|reader| usize::from(reader.rows()) == 0) {
                    return Ok(());
                }
                scan()
            })
    }
}
