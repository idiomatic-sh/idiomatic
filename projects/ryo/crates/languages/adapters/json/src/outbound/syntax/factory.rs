//! Builds the syntax adapters, one function each. Every dependency arrives as a parameter from
//! the edge that composes. A factory builds nothing else, chooses nothing, and is called only by
//! an edge.

use crate::outbound::syntax::interface::SyntaxPort;

/// The `jsonc_parser` syntax adapter: the parser library the language reads with.
#[must_use = "returns the jsonc_parser syntax adapter"]
pub(crate) fn jsonc_parser<I>(
    instruments: I,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapters::jsonc_parser::adapter::SyntaxJsoncParserAdapter {
        source,
        instruments,
    }
}
