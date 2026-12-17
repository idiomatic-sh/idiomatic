//! Construct the worker's vocabulary service.
use super::service::SyntaxService;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;

/// Bind vocabulary measurement and the node encoder at registration.
pub(crate) fn new<I, C>(
    instruments: I,
    cells: C,
    lookup: impl TreeLookup,
) -> impl SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    C: Cells + Clone + Send + Sync + 'static,
{
    SyntaxService::new(instruments, cells, lookup)
}
