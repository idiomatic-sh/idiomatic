//! Bind the selected strategy to one set of opened paths.
use super::service::SelectionScanService;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use instrumentation::Instruments;

/// Use the binding recorder throughout the request.
pub(crate) fn new<'scan, I, P>(
    kit: &'scan I,
    paths: P,
) -> impl SelectionScanServicePort<'scan> + 'scan
where
    I: Instruments,
    P: SelectionPathsServicePort + 'scan,
{
    SelectionScanService::new(kit, paths)
}
