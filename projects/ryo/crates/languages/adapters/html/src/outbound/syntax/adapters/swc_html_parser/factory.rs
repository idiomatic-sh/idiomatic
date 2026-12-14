//! Bind the selected inputs to the `swc_html_parser` syntax adapter.

use crate::domain::bases::types::BaseReader;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "returns the SWC HTML parser adapter implementing SyntaxOutboundPort"]
pub(crate) fn new<I>(
    instruments: I,
    bases: BaseReader<I>,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxSwcHtmlParserAdapter::new(instruments, bases, source)
}
