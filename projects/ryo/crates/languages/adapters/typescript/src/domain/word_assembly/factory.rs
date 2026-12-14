//! Bind composite name operations to the worker.

use super::interface::WordAssemblyServicePort;

/// Create the worker's name assembler.
pub(crate) fn new<I>(instruments: I) -> impl WordAssemblyServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::WordAssemblyService::new(instruments)
}
