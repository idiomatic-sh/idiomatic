//! Construct the walked target reader behind its contract.
use crate::domain::nodes::interface::NodesServicePort;
use crate::domain::tokens::interface::TokensServicePort;
use ryo_language::Instruments;
use ryo_language::Symbol;

use crate::domain::file_view::interface::FileViewServicePort;

/// Bind file access, link classification and symbol encoding for this worker.
pub(crate) fn new<I, V, T, S>(
    instruments: I,
    nodes: impl NodesServicePort + Clone,
    tokens: impl TokensServicePort + Clone,
    view: V,
    targets: T,
    unknown_symbol: S,
) -> impl super::interface::WalkedTargetsServicePort<I> + Clone
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I> + Clone,
    T: ryo_language::Targets + Clone + Send + Sync + 'static,
    S: Fn(ryo_language::UnknownReason) -> Symbol + Clone + Send + Sync + 'static,
{
    super::service::WalkedTargetsService::new(
        instruments,
        nodes,
        tokens,
        view,
        targets,
        unknown_symbol,
    )
}
