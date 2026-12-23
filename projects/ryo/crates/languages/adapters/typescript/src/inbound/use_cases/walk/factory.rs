//! Bind TypeScript's selected worker ports.
use super::readers::fills::interface::EmbeddedReadersServicePort;
use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::model::interface::ModelServicePort;
use crate::inbound::use_cases::walk::readers::fills::interface::ReaderVocabulary;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::types::ParserRoles;
use crate::types::WalkNotes;
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::project::types::FlowRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_tree_factory::interface::SyntaxTreeFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Construct the worker with its caller's ports and bound readers.
pub(crate) fn new<
    S,
    L,
    K,
    R,
    E,
    H,
    N,
    T,
    Syntax,
    Fields,
    M,
    Placing,
    Holding,
    Numbered,
    F,
    Items,
    Decoder,
    Vocabulary,
    Terms,
    ParserFactory,
    LanguageFactory,
    VocabularyFactory,
    FillsFactory,
    VueFactory,
    SvelteFactory,
    CodecFactory,
    ViewsFactory,
    SyntaxFactory,
    FieldsFactory,
    ModelFactory,
    PlacingFactory,
    HoldingFactory,
    NumberedFactory,
    FactsFactory,
    BufferFactory,
    Q,
    ReadersFactory,
    I,
    Source,
    Cells,
    Lookup,
    Words,
    Keys,
    Flow,
    Diagnostics,
    Constructors,
    Policies,
    Live,
    LiveFactory,
>(
    instruments: I,
    parts: WalkParts<TextRoles<Words, Lookup, Cells, Source, Diagnostics, Policies>, Constructors>,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = Q::Storage<S::Projection>>
+ EmbeddedReadersServicePort
+ SyntaxStreamServicePort
+ SyntaxTreeFactoryServicePort
+ PolicyServicePort
where
    Constructors: Into<(
        ParserFactory,
        LiveFactory,
        LanguageFactory,
        VocabularyFactory,
        FillsFactory,
        (VueFactory, SvelteFactory),
        CodecFactory,
        ViewsFactory,
        SyntaxFactory,
        FieldsFactory,
        ModelFactory,
        PlacingFactory,
        HoldingFactory,
        NumberedFactory,
        FactsFactory,
        BufferFactory,
        ReadersFactory,
    )>,
    Decoder: Decoded + Clone + Send + Sync + 'static,
    ParserFactory: FnOnce(I, Decoder, ParserRoles<Numbered, Holding>, Source, Lookup) -> S,
    Live: SyntaxTreeOutboundPort,
    LiveFactory: FnOnce(I, Holding, Decoder) -> Live,
    LanguageFactory: FnOnce(I) -> L,
    VocabularyFactory: FnOnce(I, Cells, Lookup, Fields, fn(&Fields) -> FieldNames) -> K,
    FillsFactory: FnOnce(I, Items) -> R,
    VueFactory: FnOnce(I) -> E,
    SvelteFactory: FnOnce(I) -> H,
    CodecFactory: FnOnce(I) -> N,
    ViewsFactory: FnOnce(I, Words, Diagnostics, Cells) -> T,
    SyntaxFactory: FnOnce(I, Decoder, Words, Lookup, T) -> Syntax,
    FieldsFactory: FnOnce(I) -> Fields,
    ModelFactory: FnOnce(I, Keys) -> M,
    PlacingFactory: FnOnce(I) -> Placing,
    HoldingFactory: FnOnce(I, Placing) -> Holding,
    NumberedFactory: FnOnce(I, Placing, Holding) -> Numbered,
    FactsFactory: FnOnce(Syntax, I) -> F,
    BufferFactory: FnOnce(I) -> Q,
    Q: BuffersServicePort,
    ReadersFactory:
        FnOnce(&I, Words, T, Syntax, M, Keys, ReaderVocabulary<Vocabulary, Terms>) -> Items,
    Words: Clone,
    Lookup: Clone,
    Cells: Clone,
    Placing: Clone,
    Holding: Clone,
    Syntax: Clone,
    Fields: FieldsServicePort,
    Policies: Into<FlowRoles<Keys, Flow, Decoder, Vocabulary, Terms>>,
    Keys: Clone,
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    K: SyntaxServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: FactNotesServicePort,
    I: Instruments,
{
    let (
        parser,
        tree,
        language,
        vocabulary,
        fills,
        (vue, svelte),
        codec,
        views,
        syntax,
        fields,
        model,
        placing,
        holding,
        numbered,
        facts,
        buffers,
        readers,
    ) = parts.constructors.into();

    let TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations,
    } = parts.roles;
    let FlowRoles {
        keys,
        flow_words,
        terms,
        decoded,
        ..
    } = relations.into();
    let kit = || instruments.clone();
    let views = views(kit(), dictionaries.clone(), diagnostics, cells.clone());
    let syntax = syntax(
        kit(),
        decoded.clone(),
        dictionaries.clone(),
        lookup.clone(),
        views.clone(),
    );
    let vocabulary = vocabulary(kit(), cells, lookup.clone(), fields(kit()), Fields::names);
    let indexes = model(kit(), keys.clone());
    let items = readers(
        &instruments,
        dictionaries,
        views.clone(),
        syntax.clone(),
        indexes.clone(),
        keys,
        ReaderVocabulary { flow_words, terms },
    );
    let placing = placing(kit());
    let holding = holding(kit(), placing.clone());
    let numbered = numbered(kit(), placing, holding.clone());
    let facts = facts(syntax, kit());
    WalkProviderService::new(
        tree(kit(), holding.clone(), decoded.clone()),
        WalkPorts {
            buffers: buffers(kit()),
            vocabulary,
            indexes,
            fills: fills(kit(), items),
            language: language(kit()),
            views,
            syntax: parser(
                kit(),
                decoded,
                ParserRoles { numbered, holding },
                source,
                lookup,
            ),
            vue: vue(kit()),
            svelte: svelte(kit()),
            notes: WalkNotes {
                facts,
                codec: codec(kit()),
            },
            instruments,
        },
    )
}
