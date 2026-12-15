//! Bind the vocabulary projection for the worker.
use super::interface::{OriginSymbolsServicePort, UnresolvedNames};
use super::service::OriginSymbolsService;
use ryo_language::Instruments;

/// Retain the worker's vocabulary and recorder across files.
pub(crate) fn new(
    vocabulary: impl UnresolvedNames + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl OriginSymbolsServicePort + Send + Sync + 'static {
    OriginSymbolsService::new(instruments, vocabulary)
}
