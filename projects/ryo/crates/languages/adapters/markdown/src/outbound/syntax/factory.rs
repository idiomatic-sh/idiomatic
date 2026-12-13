//! Factories constructing concrete `syntax` port adapters.

use super::adapters::pulldown_cmark::adapter::SyntaxPulldownCmarkAdapter;
use super::interface::SyntaxOutboundPort;

/// Builds the `pulldown_cmark` syntax adapter.
#[must_use = "returns the concrete Markdown syntax adapter"]
pub(crate) fn pulldown_cmark<I>(
    instruments: I,
    decoded: impl crate::domain::file_view::interface::RecordDecoded + Send + Sync,
    source: impl ryo_language::Trees + Send + Sync,
    grammar: impl crate::domain::syntax::interface::Syntax + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    SyntaxPulldownCmarkAdapter::new(instruments, decoded, source, grammar)
}
