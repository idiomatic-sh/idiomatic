//! Specialized pair handling and general selection fallback.
use crate::kernels::concepts::band::schema::BandHandled;
use crate::kernels::concepts::selection_scan::types::{ScanReadiness, SelectSpec};
use crate::operator_catalog::errors::OperatorFault;

/// Execution paths share one exclusive selection loan until the final column is published.
pub trait SelectionPathsServicePort {
    /// Locate the first empty reader before opening candidates.
    fn empty_input(&self) -> ScanReadiness;
    /// Decline unsupported pairs before opening any writer.
    ///
    /// # Errors
    /// Propagates the first evaluation or publication error.
    fn run_select_pair(&mut self, spec: SelectSpec<'_>) -> Result<BandHandled, OperatorFault>;
    /// Visit arbitrary candidates and project values in original order.
    ///
    /// # Errors
    /// Propagates the first evaluation or publication error.
    fn run_select_general(&mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault>;
}
