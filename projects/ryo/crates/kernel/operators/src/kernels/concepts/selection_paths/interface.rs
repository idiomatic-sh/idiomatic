//! Specialized pair handling and general selection fallback.
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::operator_catalog::errors::OperatorFault;

/// Execution paths share one exclusive selection loan until the final column is published.
pub(in crate::kernels::concepts) trait SelectionPathsServicePort {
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
