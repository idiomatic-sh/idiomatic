//! Configure selection dispatch for a worker.
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;

/// Select how candidate paths are dispatched for this worker.
pub trait SelectionBindingServicePort {
    /// Two-source dispatch retained by this selection.
    type Band: BandBindingServicePort;
    /// Return the caller's two-source implementation.
    fn bands(&self) -> &Self::Band;
    /// Construct the caller-selected scan over a single set of borrowed paths.
    type Scan<'scan, P>: SelectionScanServicePort<'scan> + From<(&'scan Self, P)> + 'scan
    where
        Self: 'scan,
        P: SelectionPathsServicePort + 'scan;
}
