//! Apply the bound selection to its nonempty reader set.
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::operator_catalog::errors::OperatorFault;

/// Run the full selection under the existing operation clock.
pub(crate) trait SelectKernelServicePort<'scan> {
    /// Publish the selected rows on the current writer.
    fn select_rows(self, spec: SelectSpec<'_>) -> Result<(), OperatorFault>;
}
