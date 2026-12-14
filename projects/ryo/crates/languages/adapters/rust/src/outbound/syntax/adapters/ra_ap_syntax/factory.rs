//! Bind the selected inputs to the `ra_ap_syntax` syntax adapter.

use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use ryo_language::walk::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "a syntax adapter built by the factory must be wired into a use case"]
pub(crate) fn new<I>(
    opaque: OpaqueMacros<'static>,
    instruments: I,
) -> (
    impl SyntaxOutboundPort<I, Scratch = ParserScratch>,
    ryo_language::SourceWords,
)
where
    I: ryo_language::Instruments,
{
    (
        super::adapter::SyntaxRaApSyntaxAdapter::new(opaque, instruments),
        super::adapter::source_words(),
    )
}
