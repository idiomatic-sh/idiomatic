//! Bind the selected inputs to the `ra_ap_syntax` syntax adapter.
use super::adapter::{AttributeSession, SyntaxRaApSyntaxAdapter};
use super::adapter::{ParserSession, SyntaxRaApSyntaxReader};
use super::passes::DecorationReader;
use super::passes::RustPassesReader;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Instruments;
use ryo_language::TreeReadServicePort;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// Build the parser behind the syntax port.
#[must_use = "a syntax adapter built by the factory must be wired into a use case"]
pub(crate) fn new<I>(
    opaque: OpaqueMacros<'static>,
    instruments: I,
    decoded: impl Decoded + Send + Sync + 'static,
) -> impl SyntaxReadServicePort<I, Scratch = ParserScratch> + AsRef<SourceWords> + SyntaxOutboundPort
where
    I: Instruments,
{
    SyntaxRaApSyntaxAdapter::new(opaque, instruments, decoded)
}

impl<T: TreeReadServicePort, I: Instruments, D: Decoded> ParserSession<I, T, D>
    for SyntaxRaApSyntaxReader<'_, T, I, D>
{
    type Pass<'a>
        = RustPassesReader<'a, I, T, D>
    where
        Self: 'a;
}

impl<I, D> AttributeSession for SyntaxRaApSyntaxAdapter<I, D> {
    type Reader<'a>
        = DecorationReader<'a>
    where
        Self: 'a;
}
