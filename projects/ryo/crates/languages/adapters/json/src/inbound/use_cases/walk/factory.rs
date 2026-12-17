//! Bind the provider-selected collaborators to the walk worker.
use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{JsonScratch, ParserScratch};
use crate::domain::model::interface::ModelServicePort;
use ryo_language::Instruments;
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
    M,
    R,
    F,
    G,
    Parser,
    Language,
    Syntax,
    Fills,
    View,
    Model,
    Readers,
    Words,
    Lookup,
    Cells,
    Text,
    Decoded,
    Diagnostics,
    Items,
    Values,
    V,
    Constructors,
    Q,
    BindBuffers,
>(
    instruments: I,
    parts: WalkParts<TextRoles<Words, Lookup, Cells, Text, Diagnostics, Decoded>, Constructors>,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = Q>
where
    Q: BuffersServicePort,
    BindBuffers: Fn(I, JsonScratch) -> Q + Send + Sync + 'static,
    Constructors: Into<(
        Parser,
        Language,
        Syntax,
        Fills,
        View,
        Model,
        Values,
        BindBuffers,
        Readers,
    )>,
    I: Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    M: ModelServicePort,
    Parser: FnOnce(I, F, Text) -> S,
    Language: FnOnce(I) -> L,
    Syntax: FnOnce(I, Cells, Lookup) -> G,
    Fills: FnOnce(I, Items) -> R,
    View: FnOnce(I, Words, G) -> F,
    Model: FnOnce(I) -> M,
    Values: FnOnce(I, F, Decoded) -> V,
    Readers: FnOnce(I, Diagnostics, F, V) -> Items,
    G: SyntaxServicePort + Clone + Send + Sync + 'static,
    F: FileViewServicePort<Instruments = I>,
    R: FillsServicePort<I>,
{
    let (
        parser,
        recognize,
        vocabulary,
        dispatch,
        view,
        build_model,
        build_values,
        buffers,
        build_readers,
    ) = parts.constructors.into();
    let TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations: decoded,
    } = parts.roles;
    let grammar = vocabulary(instruments.clone(), cells, lookup);
    let views = view(instruments.clone(), dictionaries, grammar.clone());
    let syntax = parser(instruments.clone(), views.clone(), source);
    let values = build_values(instruments.clone(), views.clone(), decoded);
    let readers = build_readers(instruments.clone(), diagnostics, views.clone(), values);
    let fills = dispatch(instruments.clone(), readers);
    let model = build_model(instruments.clone());
    let language = recognize(instruments.clone());
    WalkProviderService::new(WalkPorts {
        buffers,
        language,
        grammar,
        model,
        syntax,
        instruments,
        views,
        fills,
    })
}
