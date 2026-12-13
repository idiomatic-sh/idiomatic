//! Builds the syntax adapters, one function each. Every dependency arrives as a parameter from
//! the edge that composes. A factory builds nothing else, chooses nothing, and is called only by
//! an edge.

use crate::outbound::syntax::interface::SyntaxPort;

/// The `jsonc_parser` syntax adapter: the parser library the language reads with.
#[must_use = "returns the jsonc_parser syntax adapter"]
pub(crate) fn jsonc_parser<I, V, T>(instruments: I, view: V, trees: T) -> impl SyntaxPort<I>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileView + Send + Sync,
    T: ryo_language::Trees + Send + Sync,
{
    super::adapters::jsonc_parser::adapter::SyntaxJsoncParserAdapter {
        view,
        trees,
        instruments,
    }
}
