//! Bind composite name operations to the worker.
use super::interface::WordAssemblyServicePort;
use super::service::WordAssemblyService;
use ryo_language::{Dictionaries, Instruments};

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
