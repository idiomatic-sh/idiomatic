//! Bind the selected inputs to the `cssparser` syntax adapter.
use super::adapter::SyntaxCssparserAdapter;
use super::types::CssparserScratch;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::tokens::interface::TokensServicePort;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// Build the parser behind the syntax port.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn new<I, T>(
    instruments: I,
    trees: T,
    view: impl FileViewServicePort<Instruments = I>,
    targets: impl WalkedTargetsServicePort<I>,
    tokens: impl TokensServicePort,
) -> impl SyntaxReadServicePort<I, Scratch = ParserScratch<CssparserScratch>>
where
    I: Instruments,
    T: Trees + Send + Sync + 'static,
{
    SyntaxCssparserAdapter::new(instruments, trees, view, targets, tokens)
}
