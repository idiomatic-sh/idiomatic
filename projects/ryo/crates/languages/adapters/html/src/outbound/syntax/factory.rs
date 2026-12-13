//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::swc_html_parser::writer::service::LexicalWriterService;
use super::adapters::swc_html_parser::writer::service::WriteLexical;
use crate::domain::bases::interface::Bases;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `swc_html_parser` syntax adapter: the parser library the language reads with.
#[must_use = "returns the SWC HTML parser adapter implementing SyntaxPort"]
pub(crate) fn swc_html_parser<I>(
    instruments: I,
    writer: impl WriteLexical + Send + Sync,
    grammar: impl crate::domain::syntax::interface::Attributes
    + crate::domain::syntax::interface::Properties
    + Send
    + Sync,
    bases: impl Bases + Send + Sync,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxPort
where
    I: ryo_language::Instruments,
{
    super::adapters::swc_html_parser::adapter::SyntaxSwcHtmlParserAdapter {
        instruments,
        writer,
        grammar,
        bases,
        source,
    }
}

/// Bind the source-ordered token writer to the selected kit.
pub(crate) fn lexical_writer<I>(instruments: I) -> impl WriteLexical + Send + Sync
where
    I: ryo_language::Instruments,
{
    LexicalWriterService::new(instruments)
}
