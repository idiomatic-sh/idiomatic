//! Bind the vocabulary projection for the worker.
use super::interface::{ModelNames, NameBatchServicePort};
use super::service::NameBatchService;
use ryo_language::{Dictionaries, Instruments};

/// Retain the worker's vocabulary and recorder across files.
pub(crate) fn new<I>(
    vocabulary: impl ModelNames + Clone + Send + Sync + 'static,
    dictionaries: impl Dictionaries<Instruments = I>,
    instruments: I,
) -> impl NameBatchServicePort + 'static
where
    I: Instruments,
{
    NameBatchService::new(instruments, vocabulary, dictionaries)
}
