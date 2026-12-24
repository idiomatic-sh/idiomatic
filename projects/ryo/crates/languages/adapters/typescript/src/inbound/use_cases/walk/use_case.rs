//! The provider recognizes TypeScript files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! Embedded readers locate TypeScript regions before parsing.
use super::readers::fills::interface::{EmbeddedReadersServicePort, FillsServicePort};
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::buffers::types::TypeScriptBuffers;
use crate::domain::extras::types::Extra;
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    ParserScratch, PassState, TypeScriptFile, TypeScriptWalkState,
};
use crate::domain::language::constants::{
    ANALYSIS_UNREQUESTED, COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS,
};
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    CONTEXTUAL, FLOW_OPERATORS, IDENTIFIER_BYTES, NO_CONFIGURATION,
};
use crate::domain::syntax::types::{
    self as syntax_types, Dialect, Kind, MaskedScript, PatternNode, ScriptSource, ScriptStretches,
};
use crate::domain::tokens::types::Token;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::embedded::types::HostMarkup;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::types::{TypescriptPoint, WalkNotes};
use ryo_language::author::types::{ByteSlice, Bytes, SourcePath, SyntaxCompleteness};
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    Coverage, FileCompleteness, FileRelation, Fill, FillCompleteness, FillDemand, FillExtent,
    ProjectUse, Recognition, WalkRequest,
};
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::{
    ReadServicePort as _, SyntaxReadServicePort,
};
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, FileFacts, ScopedAnnotation, SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort as WalkUseCase,
};
use ryo_language::{
    AbsenceCause, Count, CountName, Demand, Dictionary, Expansions, FileSummary, Instruments,
    KindBits, MeasurementCount, Missing, NameText, OptionalCapability, PointName, Relation,
    RelationsItem, ReportText, RowsServicePort, TableFillServicePort as TableFill, TextCarriage,
    TreeReadServicePort as TreeRead, UnknownName,
};
use ryo_language::{SuppressionKind, SyntaxAcceptance, SyntaxProperty, TokenDemand};
use strum::EnumCount as _;

/// Keep script offsets and line endings aligned with the host, masking all other bytes.
fn script_bytes<'a>(
    source: ScriptSource<'_>,
    bytes: ByteSlice<'a>,
    script: &'a mut MaskedScript,
) -> Result<ByteSlice<'a>, WalkError> {
    let ScriptSource::Embedded(blocks) = source else {
        return Ok(bytes);
    };
    let host = <&[u8]>::from(bytes);
    let script = &mut script.0;
    script.clear();
    script.extend(host.iter().map(|&byte| match byte {
        b'\r' | b'\n' => byte,
        _ => b' ',
    }));
    let mut previous_end = 0;
    for block in blocks {
        let range = usize::from(block.start)..usize::from(block.end);
        if range.start < previous_end {
            return Err(WalkError::Library);
        }
        previous_end = range.end;
        // Invalid adapter offsets must not silently omit part of a component.
        let body = host.get(range.clone()).ok_or(WalkError::Library)?;
        let place = script.get_mut(range).ok_or(WalkError::Library)?;
        place.copy_from_slice(body);
    }
    Ok(ByteSlice::from(script.as_slice()))
}

/// Collaborators injected into the TypeScript walk use case.
#[derive(Debug)]
pub(super) struct WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>
where
    I: Instruments,
{
    /// Names in the selected syntax adapter's field-code order, including slot zero.
    pub(crate) vocabulary: K,
    /// Manages the indexes for this worker.
    pub(crate) indexes: M,
    /// Relation readers bound when the worker opens.
    pub(crate) fills: R,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Opens the shared tree for all lazy relation views.
    pub(crate) views: T,
    /// The parser that reads TypeScript text into the tree.
    pub(crate) syntax: S,
    /// Zero-shadow-tree syntax-tree provider adapter.
    pub(crate) tree: Tr,
    /// Reads embedded scripts from Vue components.
    pub(crate) vue: E,
    /// Reads embedded scripts from Svelte components.
    pub(crate) svelte: H,
    /// The per-file note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, F>,
    /// Construct reader-local buffers.
    pub(super) buffers: Q,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

/// One worker retains the selected parser, readers and instrumentation across files.
#[derive(Clone, Copy, Debug)]
pub(super) struct WalkProviderService<P> {
    /// The ports selected at the edge.
    ports: P,
}

impl<P> WalkProviderService<P> {
    /// Bind ports once before the worker is handed to the engine.
    #[must_use = "the worker owns its bound ports"]
    pub(super) const fn new(ports: P) -> Self {
        Self { ports }
    }
}

/// Keep host dispatch on the worker that owns both format adapters.
impl<S, Tr, E, H, N, I, L, F, R, K, T, M, Q> EmbeddedReadersServicePort
    for WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>
where
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    S: Send + Sync + 'static,
    Tr: Send + Sync + 'static,
    N: Send + Sync + 'static,
    I: Instruments,
    L: Send + Sync + 'static,
    F: Send + Sync + 'static,
    R: Send + Sync + 'static,
    K: Send + Sync + 'static,
    T: Send + Sync + 'static,
    M: Send + Sync + 'static,
    Q: Send + Sync + 'static,
{
    fn claims(&self, path: SourcePath<'_>) -> Recognition {
        match self.ports.vue.claims(path) {
            Recognition::Reads => Recognition::Reads,
            Recognition::Declines => self.ports.svelte.claims(path),
        }
    }

    fn stretches(
        &self,
        path: SourcePath<'_>,
        source: ByteSlice<'_>,
        out: &mut ScriptStretches,
    ) -> Recognition {
        out.0.clear();
        if self.ports.vue.claims(path) == Recognition::Reads {
            if let HostMarkup::Complete(markup) = HostMarkup::from(source) {
                self.ports.vue.blocks(markup, out);
            }
            return Recognition::Reads;
        }
        if self.ports.svelte.claims(path) == Recognition::Reads {
            if let HostMarkup::Complete(markup) = HostMarkup::from(source) {
                self.ports.svelte.blocks(markup, out);
            }
            return Recognition::Reads;
        }
        Recognition::Declines
    }
}

/// Walk provider for TypeScript.
impl<S, Tr, E, H, N, I, L, F, R, K, T, M, Q> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
    Tr: Send + Sync + 'static,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    Q: BuffersServicePort,
    K: SyntaxServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: FactNotesServicePort,
    I: Instruments,
{
    type Scratch = Q::Storage<S::Projection>;
    fn parser_scratch(&self) -> Self::Scratch {
        Q::Storage::from((
            self.ports.buffers.clone(),
            TypeScriptBuffers {
                blocks: ScriptStretches::default(),
                script: MaskedScript::default(),
                model: ReadIndexes::default(),
                parser: self.ports.syntax.scratch(),
            },
            self.ports.syntax.release(),
        ))
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, Tree, Self, V>;

    const KIND_COUNT: Count = Count(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        match self.ports.language.recognizes(path) {
            Recognition::Reads => Recognition::Reads,
            Recognition::Declines => self.claims(path),
        }
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        SKIPS
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from(NO_CONFIGURATION)
    }

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        UNKNOWN_REASONS
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        match relation {
            Relation::SourceLocation | Relation::PatternSyntax | Relation::PatternChild => {
                Expansions::Included
            }
            Relation::AnalyzedSource
            | Relation::Annotates
            | Relation::AnnotationEvaluation
            | Relation::Assigns
            | Relation::AttributePath
            | Relation::BindingEvent
            | Relation::BindingRead
            | Relation::BindingResolution
            | Relation::BindingShadow
            | Relation::BindingUse
            | Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::BytesLiteral
            | Relation::CallArgument
            | Relation::Comment
            | Relation::CompilerFeature
            | Relation::ConstantKey
            | Relation::Decorates
            | Relation::Defines
            | Relation::Directive
            | Relation::DocumentLink
            | Relation::EmbeddedExpression
            | Relation::Entry
            | Relation::ExpressionShape
            | Relation::ExpressionType
            | Relation::FilePackage
            | Relation::FilesystemExecutable
            | Relation::FilesystemFile
            | Relation::FilesystemLine
            | Relation::FilesystemLineCount
            | Relation::FilesystemReadFailure
            | Relation::FlowBlock
            | Relation::FlowEdge
            | Relation::FlowMember
            | Relation::FlowStep
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::Function
            | Relation::FunctionTerminal
            | Relation::Identifier
            | Relation::ImplBlock
            | Relation::ImplicitSymbol
            | Relation::Inherits
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
            | Relation::LookupScope
            | Relation::ManifestDiagnostic
            | Relation::Mapping
            | Relation::ModuleIdentity
            | Relation::NumericLiteral
            | Relation::PackageDependency
            | Relation::Parameter
            | Relation::PatternParse
            | Relation::ProjectNamespaceMembership
            | Relation::Prose
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SequenceElement
            | Relation::SourceDependency
            | Relation::StandardLibraryImport
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::StringLiteral
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree
            | Relation::TokenLink
            | Relation::TypeBound
            | Relation::Visibility
            | Relation::WorkspaceMember => Expansions::Excluded,
        }
    }

    const FILL_DEMAND: fn(Relation) -> FillDemand = |relation| {
        macro_rules! demand {
            ($( $module:ident: $relation:ident => $with:ident; )*) => {
                match relation {
                    $(Relation::$relation => FillDemand::from(FileView::$with),)*
                    _ => FillDemand::Unwanted,
                }
            };
        }
        each_reader!(demand)
    };

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        self.ports.syntax.source_words()
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        self.ports.syntax.classify_source_words(texts, out);
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

/// Walks a file with the provider and the caller's borrowed state.
pub(super) struct WalkUseCaseImpl<'a, Tree: TreeRead, W: WalkProviderServicePort, V> {
    /// Language services shared across files.
    provider: &'a W,
    /// Destination for the file's syntax tree.
    tree: &'a mut Tree,
    /// Reusable per-file working storage.
    scratch: &'a mut W::Scratch,
    /// Consumer of the completed tree and parsed model.
    visit: &'a mut V,
}

impl<'a, Tree: TreeRead, W: WalkProviderServicePort, V>
    From<(&'a W, &'a mut Tree, &'a mut W::Scratch, &'a mut V)> for WalkUseCaseImpl<'a, Tree, W, V>
{
    fn from(
        (provider, tree, scratch, visit): (&'a W, &'a mut Tree, &'a mut W::Scratch, &'a mut V),
    ) -> Self {
        Self {
            provider,
            tree,
            scratch,
            visit,
        }
    }
}

impl<S, Tr, E, H, N, I, L, F, R, K, T, M, Q, V, Tree> WalkUseCase
    for WalkUseCaseImpl<
        '_,
        Tree,
        WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>,
        V,
    >
where
    Tree: TreeRead,
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
    Tr: Send + Sync + 'static,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    Q: BuffersServicePort,
    K: SyntaxServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: FactNotesServicePort,
    I: Instruments,
    V: ParsedVisitServicePort<
        WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>,
    >,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = self.scratch.as_mut();
        let host = {
            let mark = provider
                .ports
                .instruments
                .enter(PointName::from(TypescriptPoint::Recognize));
            let found = provider.stretches(request.path, request.source, &mut scratch.blocks);
            provider.ports.instruments.leave(mark, &[]);
            found
        };
        let script_source = if host == Recognition::Reads
            && provider.ports.language.recognizes(request.path) == Recognition::Declines
        {
            ScriptSource::Embedded(&scratch.blocks.0)
        } else {
            ScriptSource::Native(request.path)
        };
        if Recognition::from(script_source) != Recognition::Reads {
            return Err(WalkError::Unsupported);
        }
        let dialect = Dialect::from(script_source);
        let script_bytes = script_bytes(script_source, request.source, &mut scratch.script)?;
        let syntax_mark = provider
            .ports
            .instruments
            .enter(PointName::from(TypescriptPoint::Syntax));
        let result = S::Script::from((
            &provider.ports.syntax,
            &mut *tree,
            &mut scratch.parser,
            dialect,
        ))
        .read(&WalkRequest {
            source: script_bytes,
            ..request
        });
        let opened = result.map(|()| provider.ports.views.open(tree.finished().as_ref()));
        provider.ports.instruments.leave(
            syntax_mark,
            &[MeasurementCount {
                name: CountName::from(COUNT_ELEMENTS),
                value: opened
                    .as_ref()
                    .map_or(0, |view| {
                        u64::try_from(usize::from(view.elements)).unwrap_or(u64::MAX)
                    })
                    .into(),
            }],
        );
        let table = opened?.table;
        provider.ports.indexes.clear(&mut scratch.model);
        let mut file = TypeScriptWalkState {
            table,
            source: request.source,
            script: script_bytes,
            file: request.file,
            model: &mut scratch.model,
            fills: request.fills,
            buffers: &mut scratch.parser.walk,
            patterns_ready: PassState::Unloaded,
        };
        self.visit.visit(ParsedFile {
            tree: table,
            request,
            model: &mut file,
        });
        provider.ports.indexes.clear(&mut scratch.model);
        Ok(())
    }
}

/// Facts required by each supported reader.
#[derive(Clone, Copy)]
enum FileView {
    /// Syntax-only view without running any lazy pass.
    Syntax,
    /// Requires `oxc_semantic` binding and diagnostic facts.
    Semantics,
    /// Control-flow facts.
    Flow,
    /// Regular-expression carriers and syntax.
    Patterns,
}

impl From<FileView> for FillDemand {
    fn from(view: FileView) -> Self {
        match view {
            FileView::Syntax => Self::Unwanted,
            FileView::Semantics | FileView::Flow | FileView::Patterns => Self::Wanted,
        }
    }
}

impl<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>
    WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>
where
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
    Tr: Send + Sync + 'static,
    R: FillsServicePort<I>,
    N: NotesOutboundPort + 'static,
    F: FactNotesServicePort,
    I: Instruments,
{
    /// Extracts and encodes per-file project notes when requested by the engine.
    fn write_notes(&self, state: &mut TypeScriptWalkState<'_>, out: &mut Bytes) {
        let note = self.ports.notes.facts.noted(&TypeScriptFile {
            table: state.table,
            source: state.source,
            file: state.file,
            model: state.model,
            semantics: None,
            flow: None,
            patterns: None,
        });
        self.ports.notes.codec.write(&note, out);
    }

    /// Parse pattern carriers once, only if a reader asks for them.
    fn open_view<'v>(
        &self,
        state: &'v mut TypeScriptWalkState<'_>,
        view: FileView,
    ) -> TypeScriptFile<'v> {
        if matches!(view, FileView::Patterns) && state.patterns_ready == PassState::Unloaded {
            self.ports.syntax.read_patterns(
                state.script,
                state.table,
                &state.buffers.semantics,
                &mut state.buffers.patterns,
            );
            state.patterns_ready = PassState::Loaded;
        }
        TypeScriptFile {
            table: state.table,
            source: state.source,
            file: state.file,
            model: state.model,
            semantics: matches!(view, FileView::Semantics).then_some(&state.buffers.semantics),
            flow: matches!(view, FileView::Flow).then_some(&state.buffers.flow),
            patterns: matches!(view, FileView::Patterns).then_some(&state.buffers.patterns),
        }
    }
}

/// Delegate each whole-relation request to its worker-bound reader.
macro_rules! forward {
    ($( $module:ident: $relation:ident => $with:ident; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl RowsServicePort<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                if file.fills == FillDemand::Unwanted && FillDemand::from(FileView::$with) == FillDemand::Wanted {
                    rows.partial_at(file.file, ReportText::from(ANALYSIS_UNREQUESTED), Missing::Any);
                    return Fill::Written(FillExtent::Asked);
                }
                let mut view = self.open_view(file, FileView::$with);
                self.ports.fills.$module(&mut view, words, demand, rows)
            }
        )*
    };
}

/// Generates absent filler methods returning `Fill::Absent`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
                &self,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary,
                _demand: &Demand,
                _rows: &mut impl RowsServicePort<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

impl<S, Tr, E, H, N, I, L, F, R, K, T, M, Q> FillersServicePort
    for WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>
where
    L: Send + Sync + 'static,
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
    Tr: Send + Sync + 'static,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    Q: BuffersServicePort,
    K: SyntaxServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: FactNotesServicePort,
    I: Instruments,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = TypeScriptWalkState<'f>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(forward);

    each_absent!(absent);

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        let whole = if usize::from(FileSummary::from(file.table).errors) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: whole,
            lexical: whole,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.ports.fills.coverage(relation)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        if usize::from(FileSummary::from(file.table).errors) == 0 {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|worker, file, out| {
            worker.write_notes(file, out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        match syntax_types::kind_of(kind) {
            Kind::Token(_) | Kind::Extra(_) => TextCarriage::Carries,
            Kind::Node(_) | Kind::Pattern(_) => TextCarriage::Omitted,
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}

impl<S: SyntaxOutboundPort, Tr, E, H, N, I: Instruments, L, F, R, K: SyntaxServicePort, T, M, Q>
    SyntaxStreamServicePort
    for WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>
{
    type Storage = S::Projection;
    type Session<'a, V: SyntaxVisitServicePort + 'a>
        = SyntaxSessionService<'a, Self, V>
    where
        Self: 'a;
    fn grammar(&self) -> WalkVocabulary {
        let mut grammar = self.ports.vocabulary.vocabulary();
        let operators = FLOW_OPERATORS.iter().copied().map(NameText::from);
        grammar.fixed.0.extend(operators);
        grammar
    }
    fn contextual(&self) -> &'static [SyntaxProperty] {
        CONTEXTUAL
    }
    const BINDING_BYTES: &'static [u8] = IDENTIFIER_BYTES;

    fn expression_prefix<'a>(&self, source: ByteSlice<'a>) -> impl Iterator<Item = u8> + 'a {
        <&[u8]>::from(source)
            .iter()
            .copied()
            .take_while(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'))
    }
    fn fact(
        &self,
        storage: &mut Self::Storage,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        self.ports.syntax.fact(storage, file, source, property)
    }
}

/// Borrows the registered worker and the engine sink for one visit.
pub(super) struct SyntaxSessionService<'a, W: SyntaxStreamServicePort, V> {
    /// Reusable parser storage.
    storage: &'a mut W::Storage,
    /// Grammar worker.
    worker: &'a W,
    /// Destination for grammar events.
    sink: &'a mut V,
}
impl<'a, W: SyntaxStreamServicePort, V> From<(&'a W, &'a mut V, &'a mut W::Storage)>
    for SyntaxSessionService<'a, W, V>
{
    fn from((worker, sink, storage): (&'a W, &'a mut V, &'a mut W::Storage)) -> Self {
        Self {
            storage,
            worker,
            sink,
        }
    }
}
impl<S, Tr, E, H, N, I, L, F, R, K, T, M, Q, V> SyntaxSessionServicePort
    for SyntaxSessionService<
        '_,
        WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>,
        V,
    >
where
    S: SyntaxOutboundPort,
    I: Instruments,
    K: SyntaxServicePort,
    V: SyntaxVisitServicePort,
{
    fn visit(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let syntax = &self.worker.ports.syntax;
        S::Native::from((syntax, &mut *self.sink, &mut *self.storage))
            .visit(file, source, demand, facts)
    }
}

/// Borrows the worker and consumer to lend a live zero-shadow syntax tree.
pub(super) struct TreeSessionService<'a, W: SyntaxTreeProviderServicePort, C> {
    /// Reusable tree storage.
    storage: &'a mut W::Storage,
    /// Grammar worker.
    worker: &'a W,
    /// Engine tree consumer.
    consumer: &'a mut C,
}
impl<'a, W: SyntaxTreeProviderServicePort, C> From<(&'a W, &'a mut C, &'a mut W::Storage)>
    for TreeSessionService<'a, W, C>
{
    fn from((worker, consumer, storage): (&'a W, &'a mut C, &'a mut W::Storage)) -> Self {
        Self {
            storage,
            worker,
            consumer,
        }
    }
}
impl<S, Tr, E, H, N, I, L, F, R, K, T, M, Q> SyntaxTreeProviderServicePort
    for WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>
where
    Tr: SyntaxTreeOutboundPort,
    I: Instruments,
    S: Send + Sync + 'static,
    E: Send + Sync + 'static,
    H: Send + Sync + 'static,
    N: Send + Sync + 'static,
    L: Send + Sync + 'static,
    F: Send + Sync + 'static,
    R: Send + Sync + 'static,
    K: Send + Sync + 'static,
    T: Send + Sync + 'static,
    M: Send + Sync + 'static,
    Q: Send + Sync + 'static,
{
    type Storage = Tr::Storage;
    fn storage(&self) -> Self::Storage {
        self.ports.tree.storage()
    }
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TreeSessionService<'a, Self, C>
    where
        Self: 'a;
}
impl<S, Tr, E, H, N, I, L, F, R, K, T, M, Q, C> SyntaxTreeSessionServicePort
    for TreeSessionService<
        '_,
        WalkProviderService<WalkPorts<S, Tr, E, H, N, I, L, F, R, K, T, M, Q>>,
        C,
    >
where
    Tr: SyntaxTreeOutboundPort,
    I: Instruments,
    S: Send + Sync + 'static,
    E: Send + Sync + 'static,
    H: Send + Sync + 'static,
    N: Send + Sync + 'static,
    L: Send + Sync + 'static,
    F: Send + Sync + 'static,
    R: Send + Sync + 'static,
    K: Send + Sync + 'static,
    T: Send + Sync + 'static,
    M: Send + Sync + 'static,
    Q: Send + Sync + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        Tr::Session::from((
            &self.worker.ports.tree,
            &mut *self.consumer,
            &mut *self.storage,
        ))
        .open_tree(file, source, demand)
    }
}

/// Comment policies belong to the pack. This grammar has no suppression attributes.
impl<P> PolicyServicePort for WalkProviderService<P> {
    type Facts = ();
    fn prepare(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        (): &mut Self::Facts,
    ) {
        debug_assert!(
            annotations
                .iter()
                .all(|it| usize::try_from(u32::from(it.owner.end))
                    .is_ok_and(|end| end <= <&[u8]>::from(source).len())),
            "annotation outside the source"
        );
    }
    fn decide(&self, (): &Self::Facts, request: SuppressionRequest<'_>) -> Disposition {
        match request.kind {
            SuppressionKind::Attributes => Disposition::Publish,
        }
    }
}
