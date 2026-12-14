//! Bind the selected inputs to the `jsonc_parser` syntax adapter.

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "returns the jsonc_parser syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<I>,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxJsoncParserAdapter::new(instruments, source, view)
}
