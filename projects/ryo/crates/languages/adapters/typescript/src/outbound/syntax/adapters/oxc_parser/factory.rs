//! Bind the selected inputs to the Oxc syntax adapter.
use super::adapter::{NativeSession, NativeSyntaxSessionService};
use super::adapter::{
    OxcPassSession, OxcWriterSession, SyntaxOxcParserAdapter, SyntaxOxcParserReader,
};
use super::passes::{ExpressionReader, LiteralReader, PatternReader, Stream};
use super::passes::{NativeReader, Visitors};
use super::passes::{SyntaxOxcPassReader, SyntaxOxcWriterReader};
use super::types::OxcBuffers;
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::types::ParserRoles;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{Instruments, TreeLookupServicePort};

/// Build the parser behind the syntax port.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    decoder: impl Decoded + Send + Sync + 'static,
    roles: ParserRoles<
        impl NumberedFieldsServicePort<Instruments = I>,
        impl FieldHoldingServicePort<Instruments = I>,
    >,
    source: impl Trees + Send + Sync + 'static,
    lookup: impl TreeLookupServicePort,
) -> impl SyntaxReadServicePort<I, Scratch = ParserScratch<OxcBuffers>>
+ SyntaxOutboundPort<Projection = OxcBuffers>
where
    I: Instruments,
{
    SyntaxOxcParserAdapter::new(instruments, decoder, roles, source, lookup)
}

impl<I, T, F, R, D, H> OxcPassSession<I, T, F> for SyntaxOxcParserAdapter<I, T, F, R, D, H> {
    type Expression<'a> = ExpressionReader<'a>;
    type Pass<'a>
        = SyntaxOxcPassReader<'a, I, T, F>
    where
        Self: 'a;
}

impl<I, T, F, R, D, H, Tree> OxcWriterSession<I, R, D, Tree>
    for SyntaxOxcParserReader<'_, Tree, I, T, F, R, D, H>
{
    type Writer<'a, 'ast>
        = SyntaxOxcWriterReader<'a, 'ast, I, R, D, Tree>
    where
        Self: 'a,
        'ast: 'a;
}

impl<W, Sink> NativeSession for NativeSyntaxSessionService<'_, W, Sink> {
    type Reader<'a, 'ast, Kit: 'a, V: 'a, Roles: 'a>
        = NativeReader<'a, 'ast, Kit, V, Roles>
    where
        'ast: 'a;
}
impl<I, V, H> Visitors for NativeReader<'_, '_, I, V, H> {
    type Grammar<'a, 'ast, Sink: 'a, Roles: 'a, L: Iterator> = Stream<'a, 'ast, Sink, Roles, L>;
    type Pattern<'a, T: 'a> = PatternReader<'a, T>;
    type Literals<'a, F: 'a> = LiteralReader<'a, F>;
}
