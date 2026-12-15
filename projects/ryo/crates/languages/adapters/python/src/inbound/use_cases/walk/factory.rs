//! Bind Python parsing and catalog readers to one semantic model.
use super::use_case::{WalkNotes, WalkPorts, WalkProviderService, fixed_names};

use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::service::ModelNamesService;
use crate::settings::Settings;
use crate::types::ModelLookups;
use crate::types::{PythonSemantics, PythonWalk, SemanticProvider};
use std::sync::Arc;

/// Keep the reader and parser graphs on the same worker and dictionary.
pub(crate) fn new<
    I,
    Words,
    C,
    Q,
    Diag,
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
    RendererFactory,
    LinksFactory,
    LayoutFactory,
    IndentFactory,
    FormatFactory,
    RawFactory,
    ParseFactory,
    FstringsFactory,
    TypesFactory,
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
    ryo_language::WalkParts {
        roles:
            ryo_language::TextRoles {
                dictionaries,
                lookup,
                cells,
                diagnostics,
                source: (),
                relations: settings,
            },
        constructors,
    }: ryo_language::WalkParts<
        ryo_language::TextRoles<Words, Q, C, (), Diag, Settings>,
        Constructors,
    >,
) -> WalkProviderService<
    WalkPorts<
        impl crate::domain::model_view::interface::ParsedModuleServicePort<I>,
        impl crate::outbound::notes::interface::NotesOutboundPort,
        I,
        impl crate::outbound::brace_format::interface::BraceFormatOutboundPort,
        impl crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort,
        impl crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
        impl crate::domain::fact_notes::interface::FactNotesServicePort,
        impl super::readers::fills::interface::FillsServicePort<I>,
        impl crate::domain::format_syntax::interface::FormatSyntaxServicePort<Nodes = G>
        + Send
        + Sync
        + 'static,
        impl crate::domain::raw_format::interface::RawFormatServicePort<Nodes = G>
        + Send
        + Sync
        + 'static,
        impl crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort<
            Nodes = G,
        > + Send
        + Sync
        + 'static,
        impl crate::domain::indent_region::interface::IndentRegionServicePort + Send + Sync + 'static,
        impl crate::domain::model_names::interface::NameBatchServicePort,
        impl ryo_language::walk::interface::SyntaxServicePort + Send + Sync + 'static,
    >,
>
where
    I: ryo_language::Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    C: ryo_language::Cells + Clone + Send + Sync + 'static,
    Q: ryo_language::TreeLookup,
    Diag: ryo_language::DiagnosticRows + Send + Sync + 'static,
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
        LinksFactory,
        LayoutFactory,
        IndentFactory,
        FormatFactory,
        RawFactory,
        ParseFactory,
        FstringsFactory,
        TypesFactory,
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
    SyntaxFactory: FnOnce(I, C, Q, Labels, crate::types::FixedCatalog) -> Y,
    FillsFactory: FnOnce(I, Readers) -> R,
    CodecFactory: FnOnce(I) -> N,
    BraceFactory: FnOnce(Brace, I) -> B,
    PercentFactory: FnOnce(Percent, I) -> F,
    ExpressionFactory: FnOnce(I) -> L,
    NodesFactory: FnOnce() -> G,
    LabelsFactory: FnOnce(I) -> Labels,
    DeclareFactory: FnOnce(
        ModelLexicalService,
        I,
    ) -> <PythonSemantics as SemanticProvider<I>>::Declarations<
        ModelLexicalService,
    >,
    DefineFactory: FnOnce(
        ModelLexicalService,
        <PythonSemantics as SemanticProvider<I>>::Declarations<ModelLexicalService>,
        I,
    ) -> <PythonSemantics as SemanticProvider<I>>::Definitions<
        ModelLexicalService,
    >,
    ResolveFactory: FnOnce(
        ModelLexicalService,
        <PythonSemantics as SemanticProvider<I>>::Declarations<ModelLexicalService>,
        <PythonSemantics as SemanticProvider<I>>::Definitions<ModelLexicalService>,
        ModelNamesService,
        I,
    ) -> <PythonSemantics as SemanticProvider<I>>::ModelResolution<
        ModelLexicalService,
    >,
    LookupsFactory: FnOnce(
        ModelLexicalService,
        I,
        DeclareFactory,
        DefineFactory,
        ResolveFactory,
    ) -> ModelLookups<I, ModelLexicalService>,
    BuilderFactory: FnOnce(
        &ModelLookups<I, ModelLexicalService>,
    ) -> <PythonSemantics as SemanticProvider<I>>::Builder,
    BatchFactory: FnOnce(ModelNamesService, Words, I) -> Voc,
    OriginsFactory:
        FnOnce(crate::domain::unresolved_names::service::UnresolvedNamesService, I) -> Origins,
    BuiltinsFactory:
        FnOnce(crate::domain::qualification::service::QualificationService, I) -> Builtins,
    LexicalFactory: FnOnce(
        ModelLexicalService,
        ModelNamesService,
        G,
        C,
        <PythonSemantics as SemanticProvider<I>>::ModelResolution<ModelLexicalService>,
        crate::domain::lexical_facts::interface::LexicalVocabulary<Voc, Origins, Builtins>,
        I,
    ) -> Lexical,
    LiteralsFactory: FnOnce(Voc, G, I) -> <PythonSemantics as SemanticProvider<I>>::Literals<Voc>,
    RendererFactory: FnOnce(Voc, I) -> crate::domain::rendering::service::RenderingService<I, Voc>,
    LinksFactory: FnOnce(I) -> Links,
    LayoutFactory: FnOnce(G, Links, I) -> Layout,
    IndentFactory: FnOnce(Voc, G, Layout, C, I) -> U,
    FormatFactory: FnOnce(Voc, G, I) -> D,
    RawFactory: FnOnce(Q, Voc, G, I) -> P,
    ParseFactory: FnOnce(Q, Voc, G, I) -> T,
    FstringsFactory: FnOnce(Voc, G, I) -> <PythonSemantics as SemanticProvider<I>>::FStrings<Voc>,
    TypesFactory: FnOnce(G, I) -> crate::domain::type_facts::service::TypeFactsService<I, G>,
    ChildFactory: FnOnce(I) -> Children,
    FieldsFactory: FnOnce(I, Children) -> Fields,
    AnnotationsFactory: FnOnce(
        <PythonSemantics as SemanticProvider<I>>::Builder,
        ModelLexicalService,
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
        &ModelLookups<I, ModelLexicalService>,
        G,
        <PythonSemantics as SemanticProvider<I>>::Literals<Voc>,
        Arc<Lexical>,
    ) -> Readers,
    S: crate::domain::model_view::interface::ParsedModuleServicePort<I>,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    Y: ryo_language::walk::interface::SyntaxServicePort + Send + Sync + 'static,
    R: super::readers::fills::interface::FillsServicePort<I>,
    N: crate::outbound::notes::interface::NotesOutboundPort,
    B: crate::outbound::brace_format::interface::BraceFormatOutboundPort,
    F: crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort,
    L: crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort,
    G: crate::domain::node::interface::NodeServicePort + Copy + Send + Sync + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    Lexical:
        crate::domain::lexical_facts::interface::LexicalFactsServicePort + Send + Sync + 'static,
    U: crate::domain::indent_region::interface::IndentRegionServicePort + Send + Sync + 'static,
    D: crate::domain::format_syntax::interface::FormatSyntaxServicePort<Nodes = G>
        + Send
        + Sync
        + 'static,
    P: crate::domain::raw_format::interface::RawFormatServicePort<Nodes = G>
        + Send
        + Sync
        + 'static,
    T: crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort<
            Nodes = G,
        > + Send
        + Sync
        + 'static,
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    Readers: super::readers::fills::interface::RelationReadersServicePort<I>,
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
        links,
        layout,
        indent,
        format,
        raw,
        parse,
        fstrings,
        types,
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
    let origin = crate::domain::unresolved_names::service::UnresolvedNamesService;
    let qualification = crate::domain::qualification::service::QualificationService;

    let vocabulary = crate::domain::lexical_facts::interface::LexicalVocabulary {
        batch: spelling.clone(),
        origins: origins(origin, kit()),
        builtins: builtins(qualification, kit()),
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
    let fixed = fixed_names();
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
        fstrings: fstrings(words(), nodes, kit()),
        direct,
        types: types(nodes, kit()),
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
