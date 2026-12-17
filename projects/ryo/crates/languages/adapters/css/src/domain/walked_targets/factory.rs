//! Construct the walked target reader behind its contract.
use super::interface::WalkedTargetsServicePort;
use super::service::WalkedTargetsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::nodes::interface::NodesServicePort;
use crate::domain::tokens::interface::TokensServicePort;
use ryo_language::Instruments;
use ryo_language::Symbol;
use ryo_language::UnknownReason;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as Targets;

/// Bind file access, link classification and symbol encoding for this worker.
pub(crate) fn new<I, V, T, S>(
    instruments: I,
    nodes: impl NodesServicePort + Clone,
    tokens: impl TokensServicePort + Clone,
    view: V,
    targets: T,
    unknown_symbol: S,
) -> impl WalkedTargetsServicePort<I> + Clone
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I> + Clone,
    T: Targets + Clone + Send + Sync + 'static,
    S: Fn(UnknownReason) -> Symbol + Clone + Send + Sync + 'static,
{
    WalkedTargetsService::new(instruments, nodes, tokens, view, targets, unknown_symbol)
}
