//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::swc_html_parser::adapter::SyntaxSwcHtmlParserAdapter;
use super::adapters::swc_html_parser::writer::service::WriteLexical;

use crate::domain::bases::interface::Bases;
use crate::domain::syntax::interface::{Attributes, Properties};
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// The `swc_html_parser` syntax adapter: the parser library the language reads with.
#[must_use = "returns the SWC HTML parser adapter implementing SyntaxOutboundPort"]
pub(crate) fn swc_html_parser<I>(
    instruments: I,
    writer: impl WriteLexical + Send + Sync,
    grammar: impl Attributes + Properties + Send + Sync,
    bases: impl Bases + Send + Sync,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxOutboundPort
where
    I: ryo_language::Instruments,
{
    SyntaxSwcHtmlParserAdapter::new(instruments, writer, grammar, bases, source)
}
