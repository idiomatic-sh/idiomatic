//! Bind the selected inputs to the Oxc syntax adapter.
use super::adapter::{
    OxcPassSession, OxcWriterSession, SyntaxOxcParserAdapter, SyntaxOxcParserReader,
};
use super::passes::{SyntaxOxcPassReader, SyntaxOxcWriterReader};
use super::types::OxcBuffers;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{Instruments, TreeLookupServicePort};

/// Build the parser behind the syntax port.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    decoder: impl Decoded + Send + Sync + 'static,
    roles: impl NumberedFieldsServicePort<Instruments = I>,
    source: impl Trees + Send + Sync + 'static,
    lookup: impl TreeLookupServicePort,
) -> impl SyntaxReadServicePort<I, Scratch = ParserScratch<OxcBuffers>>
+ SyntaxOutboundPort<Projection = OxcBuffers>
where
    I: Instruments,
{
    SyntaxOxcParserAdapter::new(instruments, decoder, roles, source, lookup)
}

impl<I, T, F, R, D> OxcPassSession<I, T, F> for SyntaxOxcParserAdapter<I, T, F, R, D> {
    type Pass<'a>
        = SyntaxOxcPassReader<'a, I, T, F>
    where
        Self: 'a;
}

impl<I, T, F, R, D, Tree> OxcWriterSession<I, R, D, Tree>
    for SyntaxOxcParserReader<'_, Tree, I, T, F, R, D>
{
    type Writer<'a, 'ast>
        = SyntaxOxcWriterReader<'a, 'ast, I, R, D, Tree>
    where
        Self: 'a,
        'ast: 'a;
}
