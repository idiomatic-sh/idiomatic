//! Composition contract shared by the scalar and physical operation implementations.
/// The recorder installed when constructing an operation owner for this worker.
pub(crate) trait ObservationServicePort {
    /// Recorder selected by the composition root.
    type Kit: instrumentation::Instruments;
    /// Borrow the recorder for an operation invoked on this owner.
    fn operation_observer(&self) -> &Self::Kit;
}
