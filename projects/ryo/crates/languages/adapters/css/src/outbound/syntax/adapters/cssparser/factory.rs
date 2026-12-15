//! Bind the selected inputs to the `cssparser` syntax adapter.
use super::adapter::SyntaxCssparserAdapter;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::tokens::interface::TokensServicePort;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::{Instruments, Trees};

/// Build the parser behind the syntax port.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn new<I, T>(
    instruments: I,
    trees: T,
    view: impl FileViewServicePort<Instruments = I>,
    targets: impl WalkedTargetsServicePort<I>,
    tokens: impl TokensServicePort,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch>
where
    I: Instruments,
    T: Trees + Send + Sync + 'static,
{
    SyntaxCssparserAdapter::new(instruments, trees, view, targets, tokens)
}
