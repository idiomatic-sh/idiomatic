//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::cssparser::adapter::SyntaxCssparserAdapter;
use super::adapters::cssparser::writer::service::WriteSheet;

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// The `cssparser` syntax adapter: Servo's CSS parser.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn cssparser<I>(
    instruments: I,
    writer: impl WriteSheet<I> + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    SyntaxCssparserAdapter::new(instruments, writer)
}
