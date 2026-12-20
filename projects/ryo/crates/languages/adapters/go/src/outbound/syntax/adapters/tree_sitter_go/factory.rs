//! Bind the selected inputs to the `tree_sitter_go` syntax adapter.

use super::adapter::SyntaxTreeSitterGoAdapter;
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::grammar::interface::GrammarAssemblyServicePort;
use crate::domain::pieces::interface::PieceOrderingServicePort;
use crate::domain::roles::interface::RolesServicePort;
use crate::domain::tree_shapes::interface::TreeShapesServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as WalkScratch;
/// Build the parser behind the syntax port.
#[must_use = "returns the tree-sitter-go syntax adapter"]
pub(crate) fn new<I, Q>(
    instruments: I,
    scratch: Q,
    source: impl Trees + Send + Sync + 'static,
    grammar: impl GrammarAssemblyServicePort + Send + Sync + 'static,
    shapes: impl TreeShapesServicePort + Send + Sync + 'static,
    order: impl PieceOrderingServicePort + Send + Sync + 'static,
    roles: impl RolesServicePort + Send + Sync + 'static,
) -> impl SyntaxReadServicePort<I, Scratch: WalkScratch>
where
    I: Instruments,
    Q: BuffersServicePort,
{
    SyntaxTreeSitterGoAdapter::new(instruments, source, grammar, shapes, order, roles, scratch)
}
