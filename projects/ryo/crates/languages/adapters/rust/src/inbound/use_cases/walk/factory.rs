//! Bind the worker to the ports selected at the provider edge.
use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::fact_extraction::interface::FactExtractionServicePort;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::RustScratch;
use crate::domain::mention::interface::MentionServicePort;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::syntax::types::LiteralDecoder;
use crate::domain::syntax::types::OpaqueMacros;
use crate::domain::syntax::types::ParserScratch;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort as RustSyntaxOutboundPort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::types::RustReaderInputs;
use ryo_language::Instruments;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::project::types::ExpansionRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Keep the selected ports for the lifetime of this worker.
pub(crate) fn new<
    S,
    L,
    Y,
    H,
    N,
    V,
    Fields,
    Labels,
    D,
    ScopeReader,
    Navigation,
    M,
    Refinements,
    F,
    Items,
    ParserFactory,
    LanguageFactory,
    VocabularyFactory,
    FillsFactory,
    CodecFactory,
    ViewFactory,
    FieldsFactory,
    LabelsFactory,
    ModelFactory,
    NavigationFactory,
    ScopesFactory,
    MentionFactory,
    RefinementsFactory,
    FactsFactory,
    ReadersFactory,
    Reset,
    Buffers,
    I,
    Cells,
    Lookup,
    Words,
    Elements,
    Decoded,
    Symbols,
    Names,
    Builders,
    Marks,
    Shapes,
    Index,
    Constructors,
    Policies,
    Columns,
    Spelling,
    ColumnsFactory,
    SpellingFactory,
    TreeAdapter,
    TreeFactory,
>(
    instruments: I,
    parts: WalkParts<TextRoles<Words, Lookup, Cells, (), (), Policies>, Constructors>,
) -> impl WalkProviderServicePort<Instruments = I>
+ SyntaxStreamServicePort
+ SyntaxTreeProviderServicePort
+ PolicyServicePort
where
    I: Instruments,
    Constructors: Into<(
        ParserFactory,
        LanguageFactory,
        VocabularyFactory,
        FillsFactory,
        CodecFactory,
        ViewFactory,
        FieldsFactory,
        LabelsFactory,
        ModelFactory,
        NavigationFactory,
        ScopesFactory,
        MentionFactory,
        RefinementsFactory,
        FactsFactory,
        ReadersFactory,
        Reset,
        ColumnsFactory,
        SpellingFactory,
        TreeFactory,
    )>,
    ParserFactory: FnOnce(OpaqueMacros<'static>, I, Decoded) -> S,
    LanguageFactory: FnOnce(I) -> L,
    VocabularyFactory: FnOnce(I, Cells, Lookup, Fields, fn(&Fields) -> FieldNames) -> Y,
    FillsFactory: FnOnce(I, Items) -> H,
    CodecFactory: FnOnce(I) -> N,
    ViewFactory: FnOnce(I, Words, Columns, Spelling) -> V,
    FieldsFactory: FnOnce(I, Labels) -> Fields,
    LabelsFactory: FnOnce(I) -> Labels,
    ModelFactory: FnOnce(I, Symbols, Index) -> D,
    NavigationFactory: FnOnce(I, Columns, Spelling) -> Navigation,
    Navigation: Clone,
    ScopesFactory: FnOnce(I, V, Columns, Cells, Navigation) -> ScopeReader,
    MentionFactory: FnOnce(I, V, Columns, Cells, ScopeReader) -> M,
    RefinementsFactory: FnOnce(I) -> Refinements,
    FactsFactory: FnOnce(I, Columns) -> F,
    ReadersFactory: FnOnce(
        I,
        V,
        RustReaderInputs<
            Columns,
            Cells,
            ScopeReader,
            Decoded,
            Refinements,
            Spelling,
            Symbols,
            Navigation,
            Index,
            D,
        >,
    ) -> Items,
    Cells: Clone,
    Symbols: Clone,
    Columns: Clone,
    Spelling: Clone,
    Index: Clone,
    ColumnsFactory: FnOnce(I, Lookup, LiteralDecoder) -> Columns,
    SpellingFactory: FnOnce(I) -> Spelling,
    TreeFactory: FnOnce(I, Fields) -> TreeAdapter,
    TreeAdapter: SyntaxTreeOutboundPort,
    Decoded: Clone,
    ScopeReader: Clone,
    Policies:
        Into<ExpansionRoles<Elements, Decoded, Symbols, Names, Builders, Marks, Shapes, Index>>,
    Lookup: Clone + TreeLookup,
    V: Clone + FileViewServicePort + Send + Sync + 'static,
    D: Clone + ModelServicePort + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    Fields: Clone + FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: MentionServicePort + Send + Sync + 'static,
    S: AsRef<SourceWords> + RustSyntaxOutboundPort + SyntaxOutboundPort<I, Scratch = ParserScratch>,
    N: NotesOutboundPort + 'static,
    Reset: Fn(I, RustScratch, V, D) -> Buffers + Send + Sync + 'static,
    Buffers: BuffersServicePort,
{
    let (
        parser,
        language,
        vocabulary,
        dispatch,
        codec,
        view,
        fields,
        labels,
        model,
        navigation,
        scopes,
        mention,
        refinements,
        facts,
        readers,
        reset,
        columns,
        spelling,
        syntax_tree,
    ) = parts.constructors.into();

    let TextRoles {
        dictionaries,
        lookup,
        cells,
        relations,
        ..
    } = parts.roles;
    let ExpansionRoles {
        decoded,
        symbols,
        index,
        ..
    } = relations.into();
    let kit = || instruments.clone();
    let names = spelling(kit());
    let syntax = parser(
        OpaqueMacros(&crate::domain::syntax::constants::OPAQUE_MACROS),
        kit(),
        decoded.clone(),
    );
    let elements = columns(kit(), lookup.clone(), syntax.string_decoder());
    let files = view(kit(), dictionaries, elements.clone(), names.clone());
    let fields = fields(kit(), labels(kit()));
    let syntax_tree = syntax_tree(kit(), fields.clone());
    let vocabulary = vocabulary(
        kit(),
        cells.clone(),
        lookup.clone(),
        fields.clone(),
        Fields::vocabulary,
    );
    let model = model(kit(), symbols.clone(), index.clone());
    let navigation = navigation(kit(), elements.clone(), names.clone());
    let scopes = scopes(
        kit(),
        files.clone(),
        elements.clone(),
        cells.clone(),
        navigation.clone(),
    );
    let items = readers(
        kit(),
        files.clone(),
        RustReaderInputs {
            elements: elements.clone(),
            cells: cells.clone(),
            scopes: scopes.clone(),
            decoded: decoded.clone(),
            refinements: refinements(kit()),
            names,
            shape_words: symbols,
            navigation,
            keys: index,
            model: model.clone(),
        },
    );
    let mentions = mention(kit(), files.clone(), elements.clone(), cells, scopes);
    WalkProviderService::new(
        WalkPorts {
            files,
            model,
            mentions,
            fills: dispatch(kit(), items),
            fields,
            vocabulary,
            language: language(kit()),
            source_words: *syntax.as_ref(),
            syntax,
            syntax_tree,
            facts: facts(kit(), elements),
            codec: codec(kit()),
            instruments,
        },
        reset,
    )
}
