//! Builds the syntax adapters, one function each. Every dependency arrives as a parameter from
//! the edge that composes. A factory builds nothing else, chooses nothing, and is called only by
//! an edge.

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// The `jsonc_parser` syntax adapter: the parser library the language reads with.
#[must_use = "returns the jsonc_parser syntax adapter"]
pub(crate) fn jsonc_parser<I, V, T, G>(
    instruments: I,
    view: V,
    trees: T,
    grammar: G,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileView + Send + Sync,
    G: crate::domain::syntax::interface::Syntax + Send + Sync,
    T: ryo_language::Trees + Send + Sync,
{
    super::adapters::jsonc_parser::adapter::SyntaxJsoncParserAdapter {
        grammar,
        view,
        trees,
        instruments,
    }
}
