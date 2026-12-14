//! Bind the selected inputs to the `toml_parser` syntax adapter.

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "constructs the toml_parser syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<I>,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxTomlParserAdapter::new(instruments, view, source)
}
