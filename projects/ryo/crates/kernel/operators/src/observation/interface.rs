//! Borrow the recorder chosen at composition across operator services.
use instrumentation::Instruments;
/// The recorder installed when constructing an operation owner for this worker.
pub trait ObservationServicePort {
    /// Recorder selected by the composition root.
    type Kit: Instruments;
    /// Borrow the recorder for an operation invoked on this owner.
    fn operation_observer(&self) -> &Self::Kit;
}
