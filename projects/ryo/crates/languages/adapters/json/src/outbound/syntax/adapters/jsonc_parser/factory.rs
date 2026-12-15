//! Bind the selected inputs to the `jsonc_parser` syntax adapter.

use crate::domain::file_view::types::ParserScratch;
use ryo_language::walk::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "returns the jsonc_parser syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    source: impl ryo_language::Trees + Send + Sync + 'static,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch>
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxJsoncParserAdapter::new(instruments, source, view)
}
