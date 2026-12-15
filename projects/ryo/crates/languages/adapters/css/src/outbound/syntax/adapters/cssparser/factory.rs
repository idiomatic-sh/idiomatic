//! Bind the selected inputs to the `cssparser` syntax adapter.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::walk::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn new<I, T>(
    instruments: I,
    trees: T,
    view: impl FileViewServicePort<Instruments = I>,
    targets: impl WalkedTargetsServicePort<I>,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch>
where
    I: ryo_language::Instruments,
    T: ryo_language::Trees + Send + Sync + 'static,
{
    super::adapter::SyntaxCssparserAdapter::new(instruments, trees, view, targets)
}
