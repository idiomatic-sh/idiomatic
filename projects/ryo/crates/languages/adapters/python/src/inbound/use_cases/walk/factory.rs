//! Bind Python parsing and catalog readers to one semantic model.
use super::constants::FIXED_CATALOG;
use super::readers::fills::interface::{FillsServicePort, RelationReadersServicePort};
use super::use_case::{WalkNotes, WalkPorts, WalkProviderService};
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::indent_region::interface::IndentRegionServicePort;
use crate::domain::lexical_facts::interface::{LexicalFactsServicePort, LexicalVocabulary};
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_flow::interface::ModelFlowServicePort;
use crate::domain::model_frames::interface::ModelFramesServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::ModelNamesServicePort;
use crate::domain::model_reaching::interface::ModelReachingServicePort;
use crate::domain::model_resolution::interface::ModelResolutionServicePort;
use crate::domain::model_schedule::interface::ModelScheduleServicePort;
use crate::domain::model_view::types::PythonWalkScratch;
use crate::types::{BoundModel, FileReaders, ReaderViews};
use ryo_language::PointName;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::interface::WalkServicePort;

use crate::domain::model_view::interface::{BindingPasses, ModelViewServicePort};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::qualification::types::Builtin;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::domain::rendering::interface::RenderingServicePort;
use crate::domain::standard_format_spec::interface::StandardFormatSpecServicePort;
use crate::domain::unresolved_names::interface::UnresolvedNamesServicePort;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use crate::types::{FixedCatalog, ModelLookups, PythonWalk};
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::TermsServicePort;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::project::types::{ReaderRoles, TextRoles};
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use std::sync::Arc;

/// Keep the reader and parser graphs on the same worker and dictionary.
pub(crate) fn new<
    Policy,
    I,
    Words,
    C,
    Q,
    Diag,
    Scope,
    Decl,
    Defs,
    Resolve,
    Frames,
    Schedule,
    Reach,
    Flow,
    Source,
    Constructors,
    Fields,
    Children,
    Origins,
    Terms,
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
    BindBuffers,
    ParserFactory,
    LanguageFactory,
    SyntaxFactory,
    FillsFactory,
    Selector,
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
    FramesFactory,
    ScheduleFactory,
    ReachFactory,
    FlowFactory,
    M,
    BuilderFactory,
    BatchFactory,
    OriginsFactory,
    BuiltinsFactory,
    LexicalFactory,
    LiteralsFactory,
    Lit,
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
    TreeAdapter,
    TreeFactory,
>(
    instruments: I,
    WalkParts {
        roles,
        constructors,
    }: WalkParts<TextRoles<Words, Q, C, Source, Diag, Settings>, Constructors>,
) -> impl WalkProviderServicePort<Instruments = I, Scratch: AsMut<PythonWalkScratch>>
+ SyntaxTreeProviderServicePort
+ PolicyServicePort
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    C: Cells + Clone + Send + Sync + 'static,
    Q: TreeLookup,
    Diag: DiagnosticRows + Send + Sync + 'static,
    Source: Into<ReaderRoles<Terms, Selector>>,
    Constructors: Into<(
        BindBuffers,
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
        FramesFactory,
        ScheduleFactory,
        ReachFactory,
        FlowFactory,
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
        TreeFactory,
    )>,
    BindBuffers: FnOnce(I, PointName) -> Policy,
    Policy: BuffersServicePort,
    ParserFactory: FnOnce(Settings, I, Fields, G, Ann) -> S,
    LanguageFactory: FnOnce(I) -> A,
    SyntaxFactory: FnOnce(I, C, Q, Labels, FixedCatalog) -> Y,
    FillsFactory: FnOnce(I, Readers) -> R,
    Selector: WalkServicePort + Send + Sync + 'static,
    CodecFactory: FnOnce(I) -> N,
    BraceFactory: FnOnce(Brace, I) -> B,
    PercentFactory: FnOnce(Percent, I) -> F,
    ExpressionFactory: FnOnce(I) -> L,
    NodesFactory: FnOnce(C, I) -> G,
    LabelsFactory: FnOnce(I) -> Labels,
    Scope: ModelLexicalServicePort + Clone + Send + Sync + 'static,
    Decl: ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    Defs: ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    Resolve: ModelResolutionServicePort + Clone + Send + Sync + 'static,
    Frames: ModelFramesServicePort + Clone + Send + Sync + 'static,
    Schedule: ModelScheduleServicePort + Clone + Send + Sync + 'static,
    Reach: ModelReachingServicePort + Clone + Send + Sync + 'static,
    Flow: ModelFlowServicePort + Clone + Send + Sync + 'static,
    M: ModelViewServicePort<Instruments = I> + Clone + Send + Sync + 'static,
    LookupsFactory: FnOnce(Voc, I) -> Scope,
    DeclareFactory: FnOnce(Scope, I) -> Decl,
    DefineFactory: FnOnce(Scope, Decl, Voc, I) -> Defs,
    ResolveFactory: FnOnce(Scope, Decl, Defs, Voc, I) -> Resolve,
    FramesFactory: FnOnce(I) -> Frames,
    ScheduleFactory: FnOnce(Scope, Defs, I) -> Schedule,
    ReachFactory: FnOnce(Scope, Defs, Decl, Frames, Voc, I) -> Reach,
    FlowFactory: FnOnce(Scope, Defs, Decl, Frames, Reach, I) -> Flow,
    BuilderFactory: FnOnce(
        BindingPasses<
            Scope,
            Decl::Pass<Scope, Decl, I>,
            Defs::Pass<Scope, Decl, Voc, I>,
            Resolve::Pass<Scope, Resolve, I>,
        >,
        Schedule,
        Flow,
        Voc,
        Defs,
        I,
    ) -> M,
    BatchFactory: FnOnce(Words, Origins, I) -> Voc,
    OriginsFactory: FnOnce(Terms, I) -> Origins,
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    Origins: UnresolvedNamesServicePort + Clone + Send + Sync + 'static,
    BuiltinsFactory: FnOnce(&'static [Builtin], I) -> Builtins,
    LexicalFactory: FnOnce(
        Arc<M>,
        Scope,
        Voc,
        G,
        Resolve,
        LexicalVocabulary<Voc, Origins, Builtins, C>,
        I,
    ) -> Lexical,
    Lit: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    LiteralsFactory: FnOnce(Voc, G, I) -> Lit,
    RendererFactory: FnOnce(Voc, I) -> Render,
    Render: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    LinksFactory: FnOnce(I) -> Links,
    LayoutFactory: FnOnce(G, Links, I) -> Layout,
    IndentFactory: FnOnce(Voc, G, Layout, C, I) -> U,
    FormatFactory: FnOnce(Voc, G, I) -> D,
    RawFactory: FnOnce(Q, Voc, G, I) -> P,
    ParseFactory: FnOnce(Q, Voc, G, I) -> T,
    SpecFactsFactory: FnOnce(G, I) -> SpecFacts,
    FstringsFactory: FnOnce(Voc, G, SpecFacts, Lit, I) -> Writer,
    Writer: StandardFormatSpecServicePort + Send + Sync + 'static,
    ChildFactory: FnOnce(I) -> Children,
    FieldsFactory: FnOnce(I, Children) -> Fields,
    Fields: Clone,
    TreeFactory: FnOnce(Settings, I, Fields, G) -> TreeAdapter,
    TreeAdapter: SyntaxTreeOutboundPort,
    AnnotationsFactory: FnOnce(M, Scope, Arc<Lexical>, Semantic, I) -> Ann,
    SemanticFactory: FnOnce(Voc, G, I) -> Semantic,
    FactsFactory: FnOnce(G, I) -> E,
    BracesFactory: FnOnce(I) -> Brace,
    PercentsFactory: FnOnce(I) -> Percent,
    ReadersFactory: FnOnce(
        ReaderViews<Arc<M>, G, Arc<Lexical>>,
        Q,
        Voc,
        Diag,
        &ModelLookups<I, Scope, Voc, Decl, Defs, Resolve>,
        Lit,
        Selector,
    ) -> Readers,
    S: SyntaxOutboundPort<I>,
    A: LanguageServicePort + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    N: NotesOutboundPort + 'static,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Voc: ModelNamesServicePort,
    Lexical: LexicalFactsServicePort + Send + Sync + 'static,
    U: IndentRegionServicePort + Send + Sync + 'static,
    D: FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
    P: RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
    E: FactNotesServicePort,
    Readers: RelationReadersServicePort<I>,
{
    let (
        buffers,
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
        frames,
        schedule,
        reaching,
        flow,
        builder,
        batch,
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
        syntax_tree,
    ) = constructors.into();
    let kit = || instruments.clone();
    let (settings, lookup, cells) = (roles.relations, roles.lookup.clone(), roles.cells.clone());
    let nodes = nodes(cells.clone(), kit());
    let models = (
        declare, define, resolve, lookups, frames, schedule, reaching, flow, builder,
    );
    let inputs = (
        origins,
        batch,
        builtins,
        lexical,
        literals,
        readers,
        semantic,
        annotations,
    );
    let selected = bind_catalog(kit(), roles, nodes.clone(), models, inputs);
    let words = || selected.spelling.clone();
    let table = lookup.clone();
    let grammar = syntax(kit(), cells.clone(), table, labels(kit()), FIXED_CATALOG);
    let lay = layout(nodes.clone(), links(kit()), kit());
    let direct = PythonWalk {
        renderer: renderer(words(), kit()),
        nodes: nodes.clone(),
        vocabulary: grammar,
        indentation: indent(words(), nodes.clone(), lay, cells, kit()),
        fills: fills(kit(), selected.items),
        literals: selected.literals,
        instruments: kit(),
    };
    let proj = fields(kit(), children(kit()));
    let syntax_tree = syntax_tree(settings, kit(), proj.clone(), nodes.clone());
    let specs = spec_facts(nodes.clone(), kit());
    let text = direct.literals.clone();
    let reset = PointName::from(crate::domain::language::constants::POINT_WORKER_RESET);
    WalkProviderService::new(WalkPorts {
        buffers: buffers(kit(), reset),
        spelling: selected.spelling.clone(),
        formats: format(words(), nodes.clone(), kit()),
        raw_fields: raw(lookup.clone(), words(), nodes.clone(), kit()),
        literal_parses: parse(lookup, words(), nodes.clone(), kit()),
        fstrings: fstrings(words(), nodes.clone(), specs, text, kit()),
        direct,
        language: language(kit()),
        syntax: parser(settings, kit(), proj, nodes.clone(), selected.annotations),
        syntax_tree,
        notes: WalkNotes {
            facts: facts(nodes, kit()),
            codec: codec(kit()),
        },
        brace_format: brace(braces(kit()), kit()),
        format_syntax: percent(percents(kit()), kit()),
        literal_expression: expression(instruments),
    })
}

/// Bind the model passes once, sharing their workers with the catalog readers.
fn bind_model<
    I,
    Voc,
    Scope,
    Decl,
    Defs,
    Resolve,
    Frames,
    Schedule,
    Reach,
    Flow,
    M,
    DeclareFactory,
    DefineFactory,
    ResolveFactory,
    LookupsFactory,
    FramesFactory,
    ScheduleFactory,
    ReachFactory,
    FlowFactory,
    BuilderFactory,
    Factories,
>(
    instruments: I,
    spelling: Voc,
    constructors: Factories,
) -> BoundModel<M, ModelLookups<I, Scope, Voc, Decl, Defs, Resolve>>
where
    Factories: Into<(
        DeclareFactory,
        DefineFactory,
        ResolveFactory,
        LookupsFactory,
        FramesFactory,
        ScheduleFactory,
        ReachFactory,
        FlowFactory,
        BuilderFactory,
    )>,
    I: Instruments,
    Voc: ModelNamesServicePort,
    Scope: ModelLexicalServicePort + Clone + Send + Sync + 'static,
    Decl: ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    Defs: ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    Resolve: ModelResolutionServicePort + Clone + Send + Sync + 'static,
    Frames: ModelFramesServicePort + Clone + Send + Sync + 'static,
    Schedule: ModelScheduleServicePort + Clone + Send + Sync + 'static,
    Reach: ModelReachingServicePort + Clone + Send + Sync + 'static,
    Flow: ModelFlowServicePort + Clone + Send + Sync + 'static,
    M: ModelViewServicePort<Instruments = I> + Clone + Send + Sync + 'static,
    LookupsFactory: FnOnce(Voc, I) -> Scope,
    DeclareFactory: FnOnce(Scope, I) -> Decl,
    DefineFactory: FnOnce(Scope, Decl, Voc, I) -> Defs,
    ResolveFactory: FnOnce(Scope, Decl, Defs, Voc, I) -> Resolve,
    FramesFactory: FnOnce(I) -> Frames,
    ScheduleFactory: FnOnce(Scope, Defs, I) -> Schedule,
    ReachFactory: FnOnce(Scope, Defs, Decl, Frames, Voc, I) -> Reach,
    FlowFactory: FnOnce(Scope, Defs, Decl, Frames, Reach, I) -> Flow,
    BuilderFactory: FnOnce(
        BindingPasses<
            Scope,
            Decl::Pass<Scope, Decl, I>,
            Defs::Pass<Scope, Decl, Voc, I>,
            Resolve::Pass<Scope, Resolve, I>,
        >,
        Schedule,
        Flow,
        Voc,
        Defs,
        I,
    ) -> M,
{
    let (declare, define, resolve, lookups, frames, schedule, reaching, flow, builder) =
        constructors.into();
    let kit = || instruments.clone();
    let scope = lookups(spelling.clone(), kit());
    let declarations = declare(scope.clone(), kit());
    let definitions = define(scope.clone(), declarations.clone(), spelling.clone(), kit());
    let resolution = resolve(
        scope.clone(),
        declarations.clone(),
        definitions.clone(),
        spelling.clone(),
        kit(),
    );
    let frames = frames(kit());
    let schedule = schedule(scope.clone(), definitions.clone(), kit());
    let reaching = reaching(
        scope.clone(),
        definitions.clone(),
        declarations.clone(),
        frames.clone(),
        spelling.clone(),
        kit(),
    );
    let flow = flow(
        scope.clone(),
        definitions.clone(),
        declarations.clone(),
        frames,
        reaching,
        kit(),
    );
    let builder = builder(
        BindingPasses {
            lexical: scope.clone(),
            declarations: Decl::Pass::from((scope.clone(), declarations.clone(), kit())),
            definitions: Defs::Pass::from((
                scope.clone(),
                declarations.clone(),
                spelling.clone(),
                kit(),
            )),
            resolution: Resolve::Pass::from((scope.clone(), resolution.clone(), kit())),
        },
        schedule,
        flow,
        spelling.clone(),
        definitions.clone(),
        kit(),
    );
    let model = ModelLookups {
        lexical: scope.clone(),
        declarations,
        definitions,
        resolution,
        names: spelling,
        instruments,
    };
    BoundModel { builder, model }
}

/// Share one model between eager string discovery and lazy file readers.
fn bind_catalog<
    I,
    Words,
    C,
    Q,
    Source,
    Diag,
    Selector,
    Terms,
    Origins,
    Builtins,
    Scope,
    Decl,
    Defs,
    Resolve,
    Frames,
    Schedule,
    Reach,
    Flow,
    M,
    Voc,
    Lexical,
    G,
    Lit,
    Readers,
    Semantic,
    Ann,
    Models,
    Projections,
    DeclareFactory,
    DefineFactory,
    ResolveFactory,
    LookupsFactory,
    FramesFactory,
    ScheduleFactory,
    ReachFactory,
    FlowFactory,
    BuilderFactory,
    OriginsFactory,
    BatchFactory,
    BuiltinsFactory,
    LexicalFactory,
    LiteralsFactory,
    ReadersFactory,
    SemanticFactory,
    AnnotationsFactory,
>(
    instruments: I,
    roles: TextRoles<Words, Q, C, Source, Diag, Settings>,
    nodes: G,
    models: Models,
    projections: Projections,
) -> FileReaders<Voc, Lit, Ann, Readers>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    C: Cells + Clone + Send + Sync + 'static,
    Q: TreeLookup,
    Source: Into<ReaderRoles<Terms, Selector>>,
    Diag: DiagnosticRows + Send + Sync + 'static,
    Selector: WalkServicePort + Send + Sync + 'static,
    Models: Into<(
        DeclareFactory,
        DefineFactory,
        ResolveFactory,
        LookupsFactory,
        FramesFactory,
        ScheduleFactory,
        ReachFactory,
        FlowFactory,
        BuilderFactory,
    )>,
    Projections: Into<(
        OriginsFactory,
        BatchFactory,
        BuiltinsFactory,
        LexicalFactory,
        LiteralsFactory,
        ReadersFactory,
        SemanticFactory,
        AnnotationsFactory,
    )>,
    Scope: ModelLexicalServicePort + Clone + Send + Sync + 'static,
    Decl: ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    Defs: ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    Resolve: ModelResolutionServicePort + Clone + Send + Sync + 'static,
    Frames: ModelFramesServicePort + Clone + Send + Sync + 'static,
    Schedule: ModelScheduleServicePort + Clone + Send + Sync + 'static,
    Reach: ModelReachingServicePort + Clone + Send + Sync + 'static,
    Flow: ModelFlowServicePort + Clone + Send + Sync + 'static,
    M: ModelViewServicePort<Instruments = I> + Clone + Send + Sync + 'static,
    LookupsFactory: FnOnce(Voc, I) -> Scope,
    DeclareFactory: FnOnce(Scope, I) -> Decl,
    DefineFactory: FnOnce(Scope, Decl, Voc, I) -> Defs,
    ResolveFactory: FnOnce(Scope, Decl, Defs, Voc, I) -> Resolve,
    FramesFactory: FnOnce(I) -> Frames,
    ScheduleFactory: FnOnce(Scope, Defs, I) -> Schedule,
    ReachFactory: FnOnce(Scope, Defs, Decl, Frames, Voc, I) -> Reach,
    FlowFactory: FnOnce(Scope, Defs, Decl, Frames, Reach, I) -> Flow,
    BuilderFactory: FnOnce(
        BindingPasses<
            Scope,
            Decl::Pass<Scope, Decl, I>,
            Defs::Pass<Scope, Decl, Voc, I>,
            Resolve::Pass<Scope, Resolve, I>,
        >,
        Schedule,
        Flow,
        Voc,
        Defs,
        I,
    ) -> M,
    BatchFactory: FnOnce(Words, Origins, I) -> Voc,
    OriginsFactory: FnOnce(Terms, I) -> Origins,
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    Origins: UnresolvedNamesServicePort + Clone + Send + Sync + 'static,
    BuiltinsFactory: FnOnce(&'static [Builtin], I) -> Builtins,
    LexicalFactory: FnOnce(
        Arc<M>,
        Scope,
        Voc,
        G,
        Resolve,
        LexicalVocabulary<Voc, Origins, Builtins, C>,
        I,
    ) -> Lexical,
    Lit: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    LiteralsFactory: FnOnce(Voc, G, I) -> Lit,
    AnnotationsFactory: FnOnce(M, Scope, Arc<Lexical>, Semantic, I) -> Ann,
    SemanticFactory: FnOnce(Voc, G, I) -> Semantic,
    ReadersFactory: FnOnce(
        ReaderViews<Arc<M>, G, Arc<Lexical>>,
        Q,
        Voc,
        Diag,
        &ModelLookups<I, Scope, Voc, Decl, Defs, Resolve>,
        Lit,
        Selector,
    ) -> Readers,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Voc: ModelNamesServicePort,
    Lexical: LexicalFactsServicePort + Send + Sync + 'static,
{
    let (origins, batch, builtins, lexical, literals, readers, semantic, annotations) =
        projections.into();
    let TextRoles {
        dictionaries,
        lookup,
        cells,
        diagnostics,
        source,
        ..
    } = roles;
    let kit = || instruments.clone();
    let ReaderRoles { terms, selector } = source.into();
    let origin = origins(terms, kit());
    let spelling = batch(dictionaries, origin.clone(), kit());
    let BoundModel { model, builder } = bind_model(kit(), spelling.clone(), models.into());
    let scope = model.lexical.clone();
    let vocabulary = LexicalVocabulary {
        cells,
        batch: spelling.clone(),
        origins: origin,
        builtins: builtins(crate::domain::qualification::constants::BUILTINS, kit()),
    };

    let names = model.names.clone();
    let read = model.resolution.clone();
    let view = Arc::new(builder.clone());
    let lexical = Arc::new(lexical(
        Arc::clone(&view),
        scope,
        names,
        nodes.clone(),
        read,
        vocabulary,
        kit(),
    ));
    let words = || spelling.clone();
    let literals = literals(words(), nodes.clone(), kit());
    let tree = lookup;
    let shared = Arc::clone(&lexical);
    let text = literals.clone();
    let items = readers(
        ReaderViews {
            view,
            nodes: nodes.clone(),
            lexical: shared,
        },
        tree,
        words(),
        diagnostics,
        &model,
        text,
        selector,
    );
    let expressions = semantic(words(), nodes, kit());
    let annotations = annotations(builder, model.lexical, lexical, expressions, instruments);

    FileReaders {
        spelling,
        literals,
        annotations,
        items,
    }
}
