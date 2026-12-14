//! Bind the selected inputs to the `cssparser` syntax adapter.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn new<I, T>(
    instruments: I,
    trees: T,
    view: impl FileViewServicePort<I>,
    targets: impl WalkedTargetsServicePort<I>,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
    T: ryo_language::Trees + Send + Sync,
{
    super::adapter::SyntaxCssparserAdapter::new(instruments, trees, view, targets)
}
