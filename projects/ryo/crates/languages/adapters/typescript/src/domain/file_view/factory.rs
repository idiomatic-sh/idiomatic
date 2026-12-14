//! Construct the worker's file view service.

use super::interface::FileViewServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(instruments: I) -> impl FileViewServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::FileViewService::new(instruments)
}
