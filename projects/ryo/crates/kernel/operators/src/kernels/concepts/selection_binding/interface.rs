//! Configure selection dispatch for a worker.
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatEvalServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;

/// Select how candidate paths are dispatched for this worker.
pub trait SelectionBindingServicePort {
    /// Two-source dispatch retained by this selection.
    type Band: BandBindingServicePort;
    /// Return the caller's two-source implementation.
    fn bands(&self) -> &Self::Band;
    /// Pair algorithms used by the selected two-source dispatcher.
    type PairPaths: BandPathBindingServicePort;
    /// Borrow the same algorithms for distinct and unrestricted scans.
    fn pair_paths(&self) -> &Self::PairPaths;
    /// Policy opening validated candidate cursors.
    type Candidates: CandidateCursorServicePort;
    /// Borrow the cursor provider for this scan.
    fn candidates(&self) -> &Self::Candidates;
    /// Predicate and projection compiler selection.
    type Flat: FlatEvalServicePort;
    /// Borrow the compiler provider for either path.
    fn flat(&self) -> &Self::Flat;
    /// Construct the caller-selected scan over a single set of borrowed paths.
    type Scan<'scan, P>: SelectionScanServicePort<'scan> + From<(&'scan Self, P)> + 'scan
    where
        Self: 'scan,
        P: SelectionPathsServicePort + 'scan;
}
