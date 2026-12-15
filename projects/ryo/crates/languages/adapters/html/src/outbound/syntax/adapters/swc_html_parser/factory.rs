//! Bind the selected inputs to the `swc_html_parser` syntax adapter.

use crate::domain::bases::interface::Bases;
use ryo_language::walk::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "returns the SWC HTML parser adapter implementing SyntaxOutboundPort"]
pub(crate) fn new<I, B>(
    instruments: I,
    bases: B,
    source: impl ryo_language::Trees + Send + Sync + 'static,
) -> impl SyntaxOutboundPort<I, Scratch = ()>
where
    I: ryo_language::Instruments,
    B: Bases + Send + Sync + 'static,
    B::Reader<I>: Send + Sync + 'static,
{
    let reader = bases.reader(instruments.clone());
    super::adapter::SyntaxSwcHtmlParserAdapter::new(instruments, bases, reader, source)
}
