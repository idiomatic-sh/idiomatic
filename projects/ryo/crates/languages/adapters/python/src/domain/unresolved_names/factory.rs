//! Bind the vocabulary projection for the worker.
use super::interface::UnresolvedNamesServicePort;
use super::service::UnresolvedNamesService;
use ryo_language::Instruments;
use ryo_language::TermsServicePort;

/// Retain the worker's vocabulary and recorder across files.
pub(crate) fn new(
    vocabulary: impl TermsServicePort + Clone + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl UnresolvedNamesServicePort + Clone + Send + Sync + 'static {
    UnresolvedNamesService::new(instruments, vocabulary)
}
