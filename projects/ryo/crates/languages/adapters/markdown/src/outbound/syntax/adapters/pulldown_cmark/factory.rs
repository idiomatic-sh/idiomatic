//! Bind the selected inputs to the `pulldown_cmark` syntax adapter.

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "returns the concrete Markdown syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxPulldownCmarkAdapter::new(instruments, source)
}
