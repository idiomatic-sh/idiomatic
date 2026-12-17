//! Bind each lent language model to the active worker's catalog recorder.
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;

/// One worker's catalog access policy, shared across its file visits.
pub trait FactAccessServicePort {
    /// An unclaimed file provides no borrowed language model.
    type Empty<'a>: FileFactsServicePort
    where
        Self: 'a;
    /// Recorder selected when the worker was built.
    type Instruments: Instruments;
    /// One visit with its own typed source. No model can outlive the visit.
    type File<'a, F>: From<(&'a Self, &'a mut F)> + FileFactsServicePort
    where
        Self: 'a,
        F: FileFactsServicePort + 'a;
    /// Recorder for the actual catalog write, excluding writer setup and publication.
    fn instruments(&self) -> &Self::Instruments;
}
