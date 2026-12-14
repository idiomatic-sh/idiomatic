//! Construct the walked target reader behind its contract.

use crate::domain::file_view::interface::FileViewServicePort;

/// Bind file access, link classification and symbol encoding for this worker.
pub(crate) fn new<I, V, T, S>(
    instruments: I,
    view: V,
    targets: T,
    terms: S,
) -> impl super::interface::WalkedTargetsServicePort<I> + Clone
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<I> + Clone,
    T: ryo_language::Targets + Clone + Send + Sync + 'static,
    S: ryo_language::Terms + Clone + Send + Sync + 'static,
{
    super::service::WalkedTargetsService::new(instruments, view, targets, terms)
}
