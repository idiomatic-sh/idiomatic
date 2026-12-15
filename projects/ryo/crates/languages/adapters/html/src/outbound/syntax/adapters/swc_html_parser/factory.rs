//! Bind the selected inputs to the `swc_html_parser` syntax adapter.
use super::adapter::SyntaxSwcHtmlParserAdapter;
use crate::domain::bases::interface::BasesServicePort;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::{Instruments, Trees};

/// Build the parser behind the syntax port.
#[must_use = "returns the SWC HTML parser adapter implementing SyntaxOutboundPort"]
pub(crate) fn new<I, B>(
    instruments: I,
    bases: B,
    source: impl Trees + Send + Sync + 'static,
) -> impl SyntaxOutboundPort<I, Scratch = ()>
where
    I: Instruments,
    B: BasesServicePort + Send + Sync + 'static,
{
    SyntaxSwcHtmlParserAdapter::new(instruments, bases, source)
}
