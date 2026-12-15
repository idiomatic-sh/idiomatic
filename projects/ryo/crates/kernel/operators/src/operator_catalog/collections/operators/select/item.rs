//! Catalog operations and row dispatch for select.
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::select_execution::interface::ProjectionShape as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SelectArguments) -> StepInputs {
    StepInputs(arguments.sources.iter().map(|source| source.step).collect())
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SelectArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    arguments.projected(shapes)
}

item!(SelectItem, Select, SelectArguments);

impl<'scan, Worker: SelectionScanServicePort<'scan>> SelectKernelServicePort<'scan> for Worker {
    fn select_rows(self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                if self.empty_input().is_some() {
                    return Ok(());
                }
                self.scan(spec)
            })
    }
}
