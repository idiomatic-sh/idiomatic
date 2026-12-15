//! Catalog operations and row dispatch for select.
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use ryo_table::table::schema::Shape;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SelectArguments) -> StepInputs {
    StepInputs(arguments.sources.iter().map(|source| source.step).collect())
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SelectArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    crate::operator_catalog::concepts::select_execution::service::projected(arguments, shapes)
}

item!(SelectItem, Select, SelectArguments);

impl<
    'scan,
    Worker: crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort<'scan>,
> crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort<'scan> for Worker
{
    fn select_rows(
        self,
        spec: crate::kernels::concepts::selection_scan::types::SelectSpec<'_>,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                if self.empty_input().is_some() {
                    return Ok(());
                }
                self.scan(spec)
            })
    }
}
