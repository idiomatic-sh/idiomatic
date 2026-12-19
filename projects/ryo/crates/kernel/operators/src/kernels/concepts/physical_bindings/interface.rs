//! Bind the same physical scans and writers during each frame loan.
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
/// Borrow the physical bindings of a worker without requesting another execution.
pub trait PhysicalBindingsServicePort: Clone + Send + Sync {
    /// Physical scan services for this worker.
    type Scans: ScanBindingsServicePort;
    /// Borrow the same physical scan services across runs.
    fn scans(&self) -> &Self::Scans;
    /// Output policy for selection and single-input kernels.
    type Writers: WritersServicePort;
    /// Open outputs using the worker's selected policy.
    fn writers(&self) -> &Self::Writers;
}
