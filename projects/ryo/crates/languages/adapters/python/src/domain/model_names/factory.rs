//! Bind the vocabulary projection for the worker.

use super::interface::{ModelNames, NameBatchServicePort};

/// Retain the worker's vocabulary and recorder across files.
pub(crate) fn new<I>(
    vocabulary: impl ModelNames + Clone + Send + Sync + 'static,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    instruments: I,
) -> impl NameBatchServicePort + 'static
where
    I: ryo_language::Instruments,
{
    super::service::NameBatchService::new(instruments, vocabulary, dictionaries)
}
