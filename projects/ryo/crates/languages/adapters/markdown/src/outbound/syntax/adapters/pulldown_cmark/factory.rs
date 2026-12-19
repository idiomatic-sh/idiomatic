//! Bind the selected inputs to the `pulldown_cmark` syntax adapter.
use super::adapter::SyntaxPulldownCmarkAdapter;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use ryo_language::Instruments;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// Build the parser behind the syntax port.
#[must_use = "returns the concrete Markdown syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    source: impl Trees + Send + Sync + 'static,
) -> impl SyntaxReadServicePort<I, Scratch = ParserScratch>
where
    I: Instruments,
{
    SyntaxPulldownCmarkAdapter::new(instruments, view, source)
}
