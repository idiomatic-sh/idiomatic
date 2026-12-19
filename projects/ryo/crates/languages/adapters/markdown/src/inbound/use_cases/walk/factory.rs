//! Bind the provider-selected collaborators to the walk worker.
use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{MarkdownScratch, ParserScratch};
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<
    I,
    S,
    L,
    G,
    R,
    F,
    Parser,
    Language,
    Syntax,
    Fills,
    View,
    Readers,
    Words,
    Lookup,
    Cells,
    Text,
    Diagnostics,
    Targets,
    Items,
    Constructors,
    Q,
    BindBuffers,
>(
    instruments: I,
    parts: WalkParts<TextRoles<Words, Lookup, Cells, Text, Diagnostics, Targets>, Constructors>,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = Q>
where
    I: Instruments,
    Q: BuffersServicePort,
    BindBuffers: Fn(I, MarkdownScratch) -> Q + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
    L: LanguageServicePort + Send + Sync + 'static,
    G: SyntaxServicePort + Clone + Send + Sync + 'static,
    R: FillsServicePort<I>,
    F: FileViewServicePort<Instruments = I> + Clone,
    Constructors: Into<(Parser, Language, Syntax, Fills, View, BindBuffers, Readers)>,
    Parser: FnOnce(I, F, Text) -> S,
    Language: FnOnce(I) -> L,
    Syntax: FnOnce(I, Cells, Lookup) -> G,
    Fills: FnOnce(I, Items) -> R,
    View: FnOnce(I, Words, G, fn(&G, FileId, Position) -> NodeId, Targets) -> F,
    Readers: FnOnce(I, Diagnostics, F) -> Items,
{
    let (parser, recognize, vocabulary, dispatch, view, buffers, build_readers) =
        parts.constructors.into();
    let TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations,
    } = parts.roles;
    let grammar = vocabulary(instruments.clone(), cells, lookup);
    let views = view(
        instruments.clone(),
        dictionaries,
        grammar.clone(),
        G::node,
        relations,
    );
    let syntax = parser(instruments.clone(), views.clone(), source);
    let readers = build_readers(instruments.clone(), diagnostics, views.clone());
    let fills = dispatch(instruments.clone(), readers);
    let language = recognize(instruments.clone());
    WalkProviderService::new(WalkPorts {
        buffers,
        language,
        syntax,
        instruments,
        views,
        grammar,
        fills,
    })
}
