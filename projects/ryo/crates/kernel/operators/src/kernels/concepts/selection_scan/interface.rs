//! Run a selection over the worker-bound sources and destination.
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::operator_catalog::errors::OperatorFault;

/// An opened selection consumes its own scan and produces rows on its bound writer.
pub(crate) trait SelectionScanServicePort<'scan> {
    /// Recorder shared by the kernel and nested band worker.
    type Kit: instrumentation::Instruments + 'scan;
    /// The recorder remains valid through result publication.
    fn observer(&self) -> &'scan Self::Kit;
    /// Locate the first empty input, if any, before opening candidate cursors.
    fn empty_input(&self) -> Option<crate::steps::types::SourceOrdinal>;
    /// Visit candidates in encounter order after the item has admitted this product.
    fn scan(self, spec: SelectSpec<'_>) -> Result<(), OperatorFault>;
}

/// Execution paths share one exclusive selection loan until the final column is published.
pub(super) trait SelectionPathsServicePort {
    /// Deduplicate projected values before publishing a pair.
    fn run_select_pair_distinct(
        &mut self,
        spec: SelectSpec<'_>,
    ) -> Result<crate::kernels::concepts::band::schema::BandHandled, OperatorFault>;
    /// Decline unsupported pairs before opening any writer.
    fn run_select_pair(
        &mut self,
        spec: SelectSpec<'_>,
    ) -> Result<crate::kernels::concepts::band::schema::BandHandled, OperatorFault>;
    /// Visit arbitrary candidates and project values in original order.
    fn run_select_general(&mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault>;
}
