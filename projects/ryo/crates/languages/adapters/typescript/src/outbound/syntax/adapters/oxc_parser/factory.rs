//! Bind the selected inputs to the `oxc_parser` syntax adapter.
use super::adapter::SyntaxOxcParserAdapter;
use super::adapter::{ParserSession, SyntaxOxcParserReader, WriterSession};
use super::passes::{
    ArenaState, SemanticState, SyntaxOxcPassReader, SyntaxOxcWriterReader, VisitorSession,
};
use super::types::OxcBuffers;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// Build the parser behind the syntax port.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    decoder: impl Decoded + Send + Sync + 'static,
    roles: impl NumberedFieldsServicePort<Instruments = I>,
    source: impl Trees + Send + Sync + 'static,
    flow_source: impl Trees + Send + Sync + 'static,
) -> impl SyntaxReadServicePort<I, Scratch = ParserScratch<OxcBuffers>>
+ SyntaxOutboundPort<Projection = OxcBuffers>
where
    I: Instruments,
{
    SyntaxOxcParserAdapter::new(instruments, decoder, roles, source, flow_source)
}

impl<I, T, F, R, D> ParserSession for SyntaxOxcParserAdapter<I, T, F, R, D> {
    type Pass<'a>
        = SyntaxOxcPassReader<'a, I, T>
    where
        Self: 'a;
}
impl<I, T, R, D, Tree> ParserSession for SyntaxOxcWriterReader<'_, I, T, R, D, Tree> {
    type Pass<'a>
        = SyntaxOxcPassReader<'a, I, T>
    where
        Self: 'a;
}
impl<Tree, I, T, F, R, D> WriterSession for SyntaxOxcParserReader<'_, Tree, I, T, F, R, D> {
    type Writer<'a>
        = SyntaxOxcWriterReader<'a, I, T, R, D, Tree>
    where
        Self: 'a;
}
impl<I, T> VisitorSession for SyntaxOxcPassReader<'_, I, T> {
    type Arena<'buf> = ArenaState<'buf>;
    type Semantic<'s, 't, 'out> = SemanticState<'s, 't, 'out>;
}
