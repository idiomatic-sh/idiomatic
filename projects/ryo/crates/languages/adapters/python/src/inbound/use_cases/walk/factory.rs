//! Bind Python parsing and catalog readers to one semantic model.
use super::readers::fills::interface::{FillsServicePort, RelationReadersServicePort};
use super::use_case;
use super::use_case::{WalkNotes, WalkPorts, WalkProviderService};
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::indent_region::interface::IndentRegionServicePort;
use crate::domain::lexical_facts::interface::{LexicalFactsServicePort, LexicalVocabulary};
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::interface::ParsedModuleServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::qualification::types::Builtin;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::domain::rendering::interface::RenderingServicePort;
use crate::domain::standard_format_spec::interface::StandardFormatSpecServicePort;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::settings::Settings;
use crate::types::{FixedCatalog, ModelLookups, PythonSemantics, PythonWalk, SemanticProvider};
use ryo_language::walk::interface::{LanguageServicePort, SyntaxServicePort};
use ryo_language::{
    Cells, DiagnosticRows, Dictionaries, Instruments, TextRoles, TreeLookup, WalkParts,
};
use std::sync::Arc;

/// Keep the reader and parser graphs on the same worker and dictionary.
pub(crate) fn new<
    I,
    Words,
    C,
    Q,
    Diag,
    Scope,
    Constructors,
    Fields,
    Children,
    Origins,
    Builtins,
    Links,
    Layout,
    Ann,
    Semantic,
    Brace,
    Percent,
    S,
    A,
    Y,
    R,
    N,
    B,
    F,
    L,
    G,
    Voc,
    Lexical,
    U,
    D,
    P,
    T,
    E,
    Readers,
    ParserFactory,
    LanguageFactory,
    SyntaxFactory,
    FillsFactory,
    CodecFactory,
    BraceFactory,
    PercentFactory,
    ExpressionFactory,
    NodesFactory,
    LabelsFactory,
    Labels,
    DeclareFactory,
    DefineFactory,
    ResolveFactory,
    LookupsFactory,
    BuilderFactory,
    BatchFactory,
    OriginsFactory,
    BuiltinsFactory,
    LexicalFactory,
    LiteralsFactory,
    Render,
    Writer,
    SpecFacts,
    RendererFactory,
    SpecFactsFactory,
    LinksFactory,
    LayoutFactory,
    IndentFactory,
    FormatFactory,
    RawFactory,
    ParseFactory,
    FstringsFactory,
    ChildFactory,
    FieldsFactory,
    AnnotationsFactory,
    SemanticFactory,
    FactsFactory,
    BracesFactory,
    PercentsFactory,
    ReadersFactory,
>(
    instruments: I,
    WalkParts {
        roles:
            TextRoles {
                dictionaries,
                lookup,
                cells,
                diagnostics,
                source: (),
                relations: settings,
            },
        constructors,
    }: WalkParts<TextRoles<Words, Q, C, (), Diag, Settings>, Constructors>,
) -> WalkProviderService<
    WalkPorts<
        impl ParsedModuleServicePort<I>,
        impl NotesOutboundPort,
        I,
        impl BraceFormatOutboundPort,
        impl FormatSyntaxOutboundPort,
        impl LiteralExpressionOutboundPort,
        impl LanguageServicePort + Send + Sync + 'static,
        impl FactNotesServicePort,
        impl FillsServicePort<I>,
        impl FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
        impl RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
        impl LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
        impl IndentRegionServicePort + Send + Sync + 'static,
        impl NameBatchServicePort,
        impl SyntaxServicePort + Send + Sync + 'static,
        impl RenderingServicePort<Instruments = I> + Send + Sync + 'static,
        impl StandardFormatSpecServicePort + Send + Sync + 'static,
    >,
>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    C: Cells + Clone + Send + Sync + 'static,
    Q: TreeLookup,
    Diag: DiagnosticRows + Send + Sync + 'static,
    PythonSemantics: SemanticProvider<I, Nodes = G>,
    Constructors: Into<(
        ParserFactory,
        LanguageFactory,
        SyntaxFactory,
        FillsFactory,
        CodecFactory,
        BraceFactory,
        PercentFactory,
        ExpressionFactory,
        NodesFactory,
        LabelsFactory,
        DeclareFactory,
        DefineFactory,
        ResolveFactory,
        LookupsFactory,
        BuilderFactory,
        BatchFactory,
        OriginsFactory,
        BuiltinsFactory,
        LexicalFactory,
        LiteralsFactory,
        RendererFactory,
        SpecFactsFactory,
        LinksFactory,
        LayoutFactory,
        IndentFactory,
        FormatFactory,
        RawFactory,
        ParseFactory,
        FstringsFactory,
        ChildFactory,
        FieldsFactory,
        AnnotationsFactory,
        SemanticFactory,
        FactsFactory,
        BracesFactory,
        PercentsFactory,
        ReadersFactory,
    )>,
    ParserFactory: FnOnce(Settings, I, Fields, G, Ann) -> S,
    LanguageFactory: FnOnce(I) -> A,
    SyntaxFactory: FnOnce(I, C, Q, Labels, FixedCatalog) -> Y,
    FillsFactory: FnOnce(I, Readers) -> R,
    CodecFactory: FnOnce(I) -> N,
    BraceFactory: FnOnce(Brace, I) -> B,
    PercentFactory: FnOnce(Percent, I) -> F,
    ExpressionFactory: FnOnce(I) -> L,
    NodesFactory: FnOnce() -> G,
    LabelsFactory: FnOnce(I) -> Labels,
    Scope: ModelLexical + Copy + Send + Sync + 'static,
    LookupsFactory: FnOnce(
        ModelLexicalService,
        I,
        DeclareFactory,
        DefineFactory,
        ResolveFactory,
    ) -> ModelLookups<I, Scope>,
    BuilderFactory:
        FnOnce(&ModelLookups<I, Scope>) -> <PythonSemantics as SemanticProvider<I>>::Builder,
    BatchFactory: FnOnce(<PythonSemantics as SemanticProvider<I>>::Names, Words, I) -> Voc,
    OriginsFactory: FnOnce(UnresolvedNamesService, I) -> Origins,
    BuiltinsFactory: FnOnce(&'static [Builtin], I) -> Builtins,
    LexicalFactory: FnOnce(
        Scope,
        <PythonSemantics as SemanticProvider<I>>::Names,
        G,
        C,
        <PythonSemantics as SemanticProvider<I>>::ModelResolution<Scope>,
        LexicalVocabulary<Voc, Origins, Builtins>,
        I,
    ) -> Lexical,
    LiteralsFactory: FnOnce(Voc, G, I) -> <PythonSemantics as SemanticProvider<I>>::Literals<Voc>,
    RendererFactory: FnOnce(Voc, I) -> Render,
    Render: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    LinksFactory: FnOnce(I) -> Links,
    LayoutFactory: FnOnce(G, Links, I) -> Layout,
    IndentFactory: FnOnce(Voc, G, Layout, C, I) -> U,
    FormatFactory: FnOnce(Voc, G, I) -> D,
    RawFactory: FnOnce(Q, Voc, G, I) -> P,
    ParseFactory: FnOnce(Q, Voc, G, I) -> T,
    SpecFactsFactory: FnOnce(G, I) -> SpecFacts,
    FstringsFactory: FnOnce(Voc, G, SpecFacts, I) -> Writer,
    Writer: StandardFormatSpecServicePort + Send + Sync + 'static,
    ChildFactory: FnOnce(I) -> Children,
    FieldsFactory: FnOnce(I, Children) -> Fields,
    AnnotationsFactory: FnOnce(
        <PythonSemantics as SemanticProvider<I>>::Builder,
        Scope,
        Arc<Lexical>,
        Semantic,
        I,
    ) -> Ann,
    SemanticFactory: FnOnce(Voc, G, I) -> Semantic,
    FactsFactory: FnOnce(G, I) -> E,
    BracesFactory: FnOnce(I) -> Brace,
    PercentsFactory: FnOnce(I) -> Percent,
    ReadersFactory: FnOnce(
        Q,
        Voc,
        Diag,
        &ModelLookups<I, Scope>,
        G,
        <PythonSemantics as SemanticProvider<I>>::Literals<Voc>,
        Arc<Lexical>,
    ) -> Readers,
    S: ParsedModuleServicePort<I>,
    A: LanguageServicePort + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    N: NotesOutboundPort,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
    G: NodeServicePort + Copy + Send + Sync + 'static,
    Voc: NameBatchServicePort,
    Lexical: LexicalFactsServicePort + Send + Sync + 'static,
    U: IndentRegionServicePort + Send + Sync + 'static,
    D: FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
    P: RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
    E: FactNotesServicePort,
    Readers: RelationReadersServicePort<I>,
{
    let (
        parser,
        language,
        syntax,
        fills,
        codec,
        brace,
        percent,
        expression,
        nodes,
        labels,
        declare,
        define,
        resolve,
        lookups,
        builder,
        names_batch,
        origins,
        builtins,
        lexical,
        literals,
        renderer,
        spec_facts,
        links,
        layout,
        indent,
        format,
        raw,
        parse,
        fstrings,
        children,
        fields,
        annotations,
        semantic,
        facts,
        braces,
        percents,
        readers,
    ) = constructors.into();
    let kit = || instruments.clone();
    let nodes = nodes();
    let model = lookups(ModelLexicalService, kit(), declare, define, resolve);
    let builder = builder(&model);
    let spelling = names_batch(model.names, dictionaries, kit());
    let origin = UnresolvedNamesService;

    let vocabulary = LexicalVocabulary {
        batch: spelling.clone(),
        origins: origins(origin, kit()),
        builtins: builtins(crate::domain::qualification::constants::BUILTINS, kit()),
    };
    let scope = model.lexical;
    let names = model.names;
    let wire = cells.clone();
    let read = model.resolution.clone();
    let lexical = Arc::new(lexical(scope, names, nodes, wire, read, vocabulary, kit()));
    let words = || spelling.clone();
    let literals = literals(words(), nodes, kit());
    let tree = lookup.clone();
    let shared = Arc::clone(&lexical);
    let fixed = use_case::fixed_names();
    let grammar = syntax(kit(), cells.clone(), lookup.clone(), labels(kit()), fixed);
    let layout = layout(nodes, links(kit()), kit());
    let text = literals.clone();
    let items = readers(tree, words(), diagnostics, &model, nodes, text, shared);
    let expressions = semantic(words(), nodes, kit());
    let annotations = annotations(builder.clone(), model.lexical, lexical, expressions, kit());
    let direct = PythonWalk {
        renderer: renderer(words(), kit()),
        nodes,
        vocabulary: grammar,
        indentation: indent(words(), nodes, layout, cells, kit()),
        fills: fills(kit(), items),
        literals,
        instruments: kit(),
    };
    let projection = fields(kit(), children(kit()));
    WalkProviderService::new(WalkPorts {
        spelling: spelling.clone(),
        formats: format(words(), nodes, kit()),
        raw_fields: raw(lookup.clone(), words(), nodes, kit()),
        literal_parses: parse(lookup, words(), nodes, kit()),
        fstrings: fstrings(words(), nodes, spec_facts(nodes, kit()), kit()),
        direct,
        language: language(kit()),
        settings,
        syntax: parser(settings, kit(), projection, nodes, annotations),
        builder,
        notes: WalkNotes {
            facts: facts(nodes, kit()),
            codec: codec(kit()),
        },
        brace_format: brace(braces(kit()), kit()),
        format_syntax: percent(percents(kit()), kit()),
        literal_expression: expression(kit()),
        instruments,
    })
}
