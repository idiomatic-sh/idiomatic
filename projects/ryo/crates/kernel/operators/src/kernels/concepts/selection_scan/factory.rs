//! Bind the selected strategy to one set of opened paths.
use super::service::SelectionScanService;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;

use instrumentation::Instruments;

/// Use the binding recorder throughout the request.
pub(crate) fn new<'scan, I, P>(kit: &'scan I, paths: P) -> SelectionScanService<'scan, I, P>
where
    I: Instruments,
    P: SelectionPathsServicePort + 'scan,
{
    SelectionScanService::new(kit, paths)
}
