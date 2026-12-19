//! Bind the selected inputs to the `ra_ap_syntax` syntax adapter.
use super::adapter::SyntaxRaApSyntaxAdapter;
use super::adapter::{ParserSession, SyntaxRaApSyntaxReader};
use super::passes::RustPassesReader;
use super::passes::arguments::OutputServicePort;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Instruments;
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

impl<Tree, I: Instruments, D> ParserSession<I> for SyntaxRaApSyntaxReader<'_, Tree, I, D>
where
    Self: OutputServicePort,
{
    type Pass<'a>
        = RustPassesReader<'a, I, Self>
    where
        Self: 'a;
}
