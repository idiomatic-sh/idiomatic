//! Worker construction.
use super::{
    concepts::file_visitor::interface::FileVisitorServicePort, interface::TreeCursorServicePort,
    service::TreeCursorService,
};
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
/// Bind the parser, visitor and recorder once per worker.
pub fn new<P, V, I>(provider: P, visitor: V, instruments: I) -> impl TreeCursorServicePort
where
    P: SyntaxTreeProviderServicePort,
    V: FileVisitorServicePort,
    I: Instruments,
{
    TreeCursorService::new(provider, visitor, instruments)
}
