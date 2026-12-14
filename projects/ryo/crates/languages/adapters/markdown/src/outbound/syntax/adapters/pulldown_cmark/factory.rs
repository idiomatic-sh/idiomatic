//! Bind the selected inputs to the `pulldown_cmark` syntax adapter.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "returns the concrete Markdown syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<I>,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxPulldownCmarkAdapter::new(instruments, view, source)
}
