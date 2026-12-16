//! Configure band dispatch for a worker.
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;

/// Bind the chosen two-source algorithm to one reader pair.
pub trait BandBindingServicePort {
    /// Keep evaluation and publication on the original worker through all attempts.
    fn bind<'scan, P>(&'scan self, paths: P) -> impl BandServicePort + 'scan
    where
        P: BandPathsServicePort + 'scan;
}
