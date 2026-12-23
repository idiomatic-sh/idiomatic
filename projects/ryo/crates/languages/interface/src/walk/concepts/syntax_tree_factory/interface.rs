//! Select the worker grammar.
use crate::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
/// A registered worker that can bind a live-tree parser independently.
pub trait SyntaxTreeFactoryServicePort {
    /// Select the language's grammar with the worker's instrumentation.
    fn syntax_tree(&self) -> impl SyntaxTreeProviderServicePort;
}
