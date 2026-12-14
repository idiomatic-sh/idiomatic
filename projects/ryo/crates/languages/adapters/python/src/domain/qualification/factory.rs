//! Bind the vocabulary projection for the worker.

use super::interface::{BuiltinWriterServicePort, Qualification};

/// Retain the worker's vocabulary and recorder across files.
pub(crate) fn new(
    vocabulary: impl Qualification + Clone + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl BuiltinWriterServicePort + Clone + Send + Sync + 'static {
    super::service::BuiltinWriterService::new(instruments, vocabulary)
}
