//! Bind the vocabulary projection for the worker.

use super::interface::{ModelNames, NameBatchServicePort};

/// Retain the worker's vocabulary and recorder across files.
pub(crate) fn new(
    vocabulary: impl ModelNames + Clone + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl NameBatchServicePort + Clone + Send + Sync + 'static {
    super::service::NameBatchService::new(instruments, vocabulary)
}
