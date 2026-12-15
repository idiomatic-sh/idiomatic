//! Construct the walked target reader behind its contract.

use crate::domain::file_view::interface::FileViewServicePort;

/// Bind file access, link classification and symbol encoding for this worker.
pub(crate) fn new<I, V, T, S>(
    instruments: I,
    view: V,
    targets: T,
    unknown_symbol: S,
) -> impl super::interface::WalkedTargetsServicePort<I> + Clone
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I> + Clone,
    T: ryo_language::Targets + Clone + Send + Sync + 'static,
    S: Fn(ryo_language::UnknownReason) -> ryo_language::Symbol + Clone + Send + Sync + 'static,
{
    super::service::WalkedTargetsService::new(
        instruments.clone(),
        crate::domain::tokens::types::UrlWriter {
            instruments: instruments.clone(),
        },
        crate::domain::nodes::types::StringWriter { instruments },
        view,
        targets,
        unknown_symbol,
    )
}
