//! Bind the description reader to the caller's recorder.
use super::interface::DescriptionServicePort;
use super::service::DescriptionReader;
use instrumentation::Instruments;

/// Construct the measured description reader.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl DescriptionServicePort + Clone + Send + Sync {
    DescriptionReader::new(instruments)
}
