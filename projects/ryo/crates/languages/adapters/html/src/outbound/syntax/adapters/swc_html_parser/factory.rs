//! Bind the selected inputs to the `swc_html_parser` syntax adapter.
use super::adapter::SyntaxSwcHtmlParserAdapter;
use crate::domain::bases::interface::BasesServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// Build the parser behind the syntax port.
#[must_use = "returns the SWC HTML parser adapter implementing SyntaxReadServicePort"]
pub(crate) fn new<I, B>(
    instruments: I,
    bases: B,
    source: impl Trees + Send + Sync + 'static,
) -> impl SyntaxReadServicePort<I, Scratch = ()>
where
    I: Instruments,
    B: BasesServicePort + Send + Sync + 'static,
{
    SyntaxSwcHtmlParserAdapter::new(instruments, bases, source)
}
