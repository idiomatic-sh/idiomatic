//! Construct the component behind its contract.

use super::interface::ModelServicePort;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(instruments: I) -> impl ModelServicePort
where
    I: ryo_language::Instruments,
{
    super::service::ModelService::new(instruments)
}
