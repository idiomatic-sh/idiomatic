//! Factories constructing concrete `syntax` port adapters.

use super::adapters::pulldown_cmark::adapter::SyntaxPulldownCmarkAdapter;
use super::interface::SyntaxPort;

/// Builds the `pulldown_cmark` syntax adapter.
#[must_use = "returns the concrete Markdown syntax adapter"]
pub(crate) fn pulldown_cmark<I>(instruments: I) -> impl SyntaxPort<I>
where
    I: ryo_language::Instruments,
{
    SyntaxPulldownCmarkAdapter { instruments }
}
