//! Configure band dispatch for a worker.
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;

use instrumentation::Instruments;

/// Bind the chosen two-source algorithm to one reader pair.
pub trait BandBindingServicePort {
    /// Instrumentation for all attempts of a bound pair.
    type Kit: Instruments;
    /// Borrow this strategy’s recorder through the bound scan.
    fn observer(&self) -> &Self::Kit;

    /// Keep evaluation and publication on the original worker through all attempts.
    type Pair<'scan, P>: BandServicePort + From<(&'scan Self, P)> + 'scan
    where
        Self: 'scan,
        P: BandPathsServicePort + 'scan;
}
