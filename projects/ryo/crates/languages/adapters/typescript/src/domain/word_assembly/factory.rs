//! Bind composite name operations to the worker.

use super::interface::WordAssemblyServicePort;

/// Create the worker's name assembler.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
) -> impl WordAssemblyServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::WordAssemblyService::new(instruments, dictionaries)
}
