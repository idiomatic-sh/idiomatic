//! Apply the selected selection strategy to an open request.
use super::types::{ScanInputs, SelectSpec};
use crate::kernels::concepts::band::schema::BandHandled;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;

/// A selection strategy over one set of opened paths.
pub(crate) struct SelectionScanService<'a, I, P> {
    /// Recorder selected before the scan opened.
    kit: &'a I,
    /// Paths with shared state and file-local projection.
    paths: P,
}

impl<'a, I: Instruments, P> SelectionScanService<'a, I, P> {
    /// Bind one set of paths for the current file.
    pub(super) const fn new(kit: &'a I, paths: P) -> Self {
        Self { kit, paths }
    }
}

impl<'scan, I: Instruments, P: SelectionPathsServicePort> SelectionScanServicePort<'scan>
    for SelectionScanService<'scan, I, P>
{
    type Kit = I;
    fn observer(&self) -> &'scan I {
        self.kit
    }
    fn empty_input(&self) -> ScanInputs {
        self.paths.empty_input()
    }
    fn scan(mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::scan)).into(), || {
                if self.paths.run_select_pair(spec)? == BandHandled::Handled {
                    return Ok(());
                }
                self.paths.run_select_general(spec)
            })
    }
}
