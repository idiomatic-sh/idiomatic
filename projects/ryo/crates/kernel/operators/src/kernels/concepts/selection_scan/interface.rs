//! Run a selection over the worker-bound sources and destination.
use crate::kernels::concepts::selection_scan::types::{ScanReadiness, SelectSpec};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;

/// An opened selection consumes its own scan and produces rows on its bound writer.
pub trait SelectionScanServicePort<'scan> {
    /// Recorder shared by the kernel and nested band worker.
    type Kit: Instruments + 'scan;
    /// The recorder remains valid through result publication.
    fn observer(&self) -> &'scan Self::Kit;
    /// Locate the first empty input, if any, before opening candidate cursors.
    fn empty_input(&self) -> ScanReadiness;
    /// Visit candidates in encounter order after the item has admitted this product.
    ///
    /// # Errors
    /// Propagates the first error from reading or projecting a candidate.
    fn scan(self, spec: SelectSpec<'_>) -> Result<(), OperatorFault>;
}
