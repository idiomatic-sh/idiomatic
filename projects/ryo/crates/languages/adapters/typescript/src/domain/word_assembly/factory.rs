//! Bind composite name operations to the worker.
use super::interface::WordAssemblyServicePort;
use super::service::WordAssemblyService;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;

/// Create the worker's name assembler.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
) -> impl WordAssemblyServicePort<Instruments = I>
where
    I: Instruments,
{
    WordAssemblyService::new(instruments, dictionaries)
}
