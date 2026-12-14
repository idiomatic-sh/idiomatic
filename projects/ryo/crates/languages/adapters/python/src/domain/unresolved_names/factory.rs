//! Bind the vocabulary projection for the worker.

use super::interface::{OriginSymbolsServicePort, UnresolvedNames};

/// Retain the worker's vocabulary and recorder across files.
pub(crate) fn new(
    vocabulary: impl UnresolvedNames + Clone + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl OriginSymbolsServicePort + Clone + Send + Sync + 'static {
    super::service::OriginSymbolsService::new(instruments, vocabulary)
}
