//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::swc_html_parser::types::LexicalWriter;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `swc_html_parser` syntax adapter: the parser library the language reads with.
#[must_use = "returns the SWC HTML parser adapter implementing SyntaxPort"]
pub(crate) fn swc_html_parser(instruments: impl ryo_language::Instruments) -> impl SyntaxPort {
    super::adapters::swc_html_parser::adapter::SyntaxSwcHtmlParserAdapter {
        writer: LexicalWriter { instruments },
    }
}
