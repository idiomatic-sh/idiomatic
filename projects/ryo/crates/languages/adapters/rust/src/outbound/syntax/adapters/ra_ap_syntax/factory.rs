//! Bind the selected inputs to the `ra_ap_syntax` syntax adapter.
use super::adapter::SyntaxRaApSyntaxAdapter;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::types::RustParser;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::{Decoded, Instruments};

/// Build the parser behind the syntax port.
#[must_use = "a syntax adapter built by the factory must be wired into a use case"]
pub(crate) fn new<I>(
    opaque: OpaqueMacros<'static>,
    instruments: I,
    decoded: impl Decoded + Send + Sync + 'static,
) -> RustParser<impl SyntaxOutboundPort<I, Scratch = ParserScratch>>
where
    I: Instruments,
{
    RustParser {
        syntax: SyntaxRaApSyntaxAdapter::new(opaque, instruments, decoded),
        source_words: super::adapter::source_words(),
    }
}
