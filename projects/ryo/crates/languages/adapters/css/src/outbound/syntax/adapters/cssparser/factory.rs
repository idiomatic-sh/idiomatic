//! Bind the selected inputs to the `cssparser` syntax adapter.

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn new<I, T>(instruments: I, trees: T) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
    T: ryo_language::Trees + Send + Sync,
{
    super::adapter::SyntaxCssparserAdapter::new(instruments, trees)
}
