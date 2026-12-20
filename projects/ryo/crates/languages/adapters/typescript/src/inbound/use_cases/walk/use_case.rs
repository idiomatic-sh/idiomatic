//! The provider recognizes TypeScript files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! Embedded readers locate TypeScript regions before parsing.
use super::readers::fills::interface::EmbeddedReadersServicePort;
use super::readers::fills::interface::FillsServicePort;
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::buffers::types::TypeScriptBuffers;
use crate::domain::extras::types::Extra;
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FlowSemanticsOutput;
use crate::domain::file_view::types::PatternSemantics;
use crate::domain::file_view::types::{
    FlowInput, FlowScope, ParserScratch, PassState, ScriptInput, TypeScriptFile,
    TypeScriptWalkState,
};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::patterns::types::CarrierPresence;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::ScriptStretches;
use crate::domain::syntax::types::{Dialect, Kind, MaskedScript, PatternNode, ScriptSource};
use crate::domain::tokens::types::Token;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::embedded::types::Markup;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::types::{TypescriptPoint, WalkNotes};
use ryo_language::author::types::{
    ByteSlice, Bytes, SourcePath, SyntaxCompleteness, ValidatedSource,
};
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
    Coverage, FileCompleteness, FileRelation, Fill, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::{
    ReadServicePort as _, SyntaxReadServicePort,
};
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort as WalkUseCase,
};
use ryo_language::{
    AbsenceCause, Count, CountName, Demand, Dictionary, Expansions, FileSummary, Instruments,
    KindBits, MeasurementCount, NameText, OptionalCapability, PointName, Relation, RelationsItem,
    RowsServicePort, TableFillServicePort as TableFill, TextCarriage,
    TreeReadServicePort as TreeRead, UnknownName,
};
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

/// Accept only complete UTF-8 hosts so extracted spans always refer to the original bytes.
fn markup_of(source: ByteSlice<'_>) -> Option<Markup<'_>> {
    let checked = ValidatedSource::from(source);
    let prefix = <&str>::from(&checked);
    (prefix.len() == <&[u8]>::from(source).len()).then_some(Markup(prefix))
}

/// Collaborators injected into the TypeScript walk use case.
#[derive(Debug)]
pub(super) struct WalkPorts<S, E, H, N, I, L, F, R, K, T, M, Q>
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
impl<S, E, H, N, I, L, F, R, K, T, M, Q> EmbeddedReadersServicePort
    for WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M, Q>>
where
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    S: Send + Sync + 'static,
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
        if self.ports.vue.claims(path) == Recognition::Reads
            || self.ports.svelte.claims(path) == Recognition::Reads
        {
            Recognition::Reads
        } else {
            Recognition::Declines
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
            if let Some(markup) = markup_of(source) {
                self.ports.vue.blocks(markup, out);
            }
            return Recognition::Reads;
        }
        if self.ports.svelte.claims(path) == Recognition::Reads {
            if let Some(markup) = markup_of(source) {
                self.ports.svelte.blocks(markup, out);
            }
            return Recognition::Reads;
        }
        Recognition::Declines
    }
}

/// Walk provider for TypeScript.
impl<S, E, H, N, I, L, F, R, K, T, M, Q> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M, Q>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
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
        if self.ports.language.recognizes(path) == Recognition::Reads
            || self.claims(path) == Recognition::Reads
        {
            Recognition::Reads
        } else {
            Recognition::Declines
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

impl<S, E, H, N, I, L, F, R, K, T, M, Q, V, Tree> WalkUseCase
    for WalkUseCaseImpl<
        '_,
        Tree,
        WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M, Q>>,
        V,
    >
where
    Tree: TreeRead,
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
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
    V: ParsedVisitServicePort<WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M, Q>>>,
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
        let walk_result = S::Script::from((
            &provider.ports.syntax,
            &mut *tree,
            &mut scratch.parser,
            dialect,
        ))
        .read(&WalkRequest {
            source: script_bytes,
            ..request
        });
        if let Err(err) = walk_result {
            provider.ports.instruments.leave(
                syntax_mark,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: 0_u64.into(),
                }],
            );
            return Err(err);
        }
        let opened = provider.ports.views.open(tree.finished().as_ref());
        let table = opened.table;
        let elements = u64::try_from(usize::from(opened.elements)).unwrap_or(u64::MAX);
        provider.ports.instruments.leave(
            syntax_mark,
            &[MeasurementCount {
                name: CountName::from(COUNT_ELEMENTS),
                value: elements.into(),
            }],
        );
        provider.ports.indexes.clear(&mut scratch.model);
        {
            let mut file = TypeScriptWalkState {
                table,
                source: request.source,
                script: ScriptInput {
                    text: script_bytes,
                    dialect,
                },
                file: request.file,
                model: &mut scratch.model,
                decoded: &scratch.parser.walk.decoded,
                semantics_buf: &mut scratch.parser.walk.semantics,
                semantics_ready: PassState::Unloaded,
                flow_buf: &mut scratch.parser.walk.flow,
                flow_graph_ready: PassState::Unloaded,
                flow_nodes_ready: PassState::Unloaded,
                patterns_buf: &mut scratch.parser.walk.patterns,
                patterns_ready: PassState::Unloaded,
                syntax_scratch: &mut scratch.parser.projection,
            };
            self.visit.visit(ParsedFile {
                tree: table,
                request,
                model: &mut file,
            });
        }
        // Only the infallible visitor can populate indexes. Release them here
        // so scratch never retains a recorder or a previous worker's ports.
        provider.ports.indexes.clear(&mut scratch.model);
        Ok(())
    }
}

/// Which lazy passes a relation requires before borrowing `TypeScriptFile`.
#[derive(Clone, Copy)]
enum LazyView {
    /// Syntax-only view without running any lazy pass.
    Syntax,
    /// Requires `oxc_semantic` binding and diagnostic facts.
    Semantics,
    /// Requires CFG blocks and edges, piggybacking semantics when unloaded.
    FlowGraph,
    /// Requires CFG steps and memberships, piggybacking graph and semantics when unloaded.
    FlowNodes,
    /// Requires regex pattern facts, triggering semantics only for `RegExp(...)` calls.
    Patterns,
    /// Triggers regex pattern facts only when the file carries regexes.
    SourceLocation,
}

/// Which control-flow pass granularity a relation requests from `ensure_flow`.
#[derive(Clone, Copy)]
enum FlowNeed {
    /// Blocks and edges only (`flow-block`, `flow-edge`).
    Graph,
    /// Node-positioned steps and memberships (`flow-step`, `flow-member`).
    Nodes,
}

impl<S, E, H, N, I, L, F, R, K, T, M, Q>
    WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M, Q>>
where
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
    R: FillsServicePort<I>,
    N: NotesOutboundPort + 'static,
    F: FactNotesServicePort,
    I: Instruments,
{
    /// Extracts and encodes per-file project notes when requested by the engine.
    fn write_notes(&self, state: &mut TypeScriptWalkState<'_, S::Projection>, out: &mut Bytes) {
        let note = self.ports.notes.facts.noted(&TypeScriptFile {
            table: state.table,
            source: state.source,
            file: state.file,
            model: state.model,
            semantics: None,
            flow: None,
            patterns: None,
            decoded: state.decoded,
        });
        self.ports.notes.codec.write(&note, out);
    }

    /// Lazily populates `state.semantics_buf` via `with_cfg(false)`.
    fn ensure_semantics(&self, state: &mut TypeScriptWalkState<'_, S::Projection>) {
        if state.semantics_ready == PassState::Unloaded {
            self.ports.syntax.read_semantics(
                state.script,
                state.table,
                state.syntax_scratch,
                state.semantics_buf,
            );
            state.semantics_ready = PassState::Loaded;
        }
    }

    /// Lazily populates `state.patterns_buf` at most once per file.
    fn ensure_patterns(&self, state: &mut TypeScriptWalkState<'_, S::Projection>) {
        if state.patterns_ready == PassState::Unloaded {
            let readable = self.ports.syntax.readable(state.script.text);
            if CarrierPresence::from((state.table, readable, state.decoded))
                == CarrierPresence::Present
            {
                self.ensure_semantics(state);
            }
            let semantics = if state.semantics_ready == PassState::Loaded {
                PatternSemantics::Present(&*state.semantics_buf)
            } else {
                PatternSemantics::Absent
            };
            self.ports.syntax.read_patterns(
                state.script.text,
                state.table,
                state.decoded,
                semantics,
                state.patterns_buf,
            );
            state.patterns_ready = PassState::Loaded;
        }
    }

    /// Lazily populates `state.flow_buf` for `need`, piggybacking semantics when unloaded.
    fn ensure_flow(&self, state: &mut TypeScriptWalkState<'_, S::Projection>, need: FlowNeed) {
        let scope = match need {
            FlowNeed::Graph if state.flow_graph_ready == PassState::Unloaded => {
                FlowScope::GraphOnly
            }
            FlowNeed::Nodes if state.flow_nodes_ready == PassState::Unloaded => {
                if state.flow_graph_ready == PassState::Unloaded {
                    FlowScope::Full
                } else {
                    FlowScope::NodesOnly
                }
            }
            FlowNeed::Graph | FlowNeed::Nodes => return,
        };
        let piggyback = state.semantics_ready == PassState::Unloaded;
        self.ports.syntax.read_flow(
            FlowInput {
                script: state.script,
                scope,
            },
            state.table,
            state.syntax_scratch,
            state.flow_buf,
            if piggyback {
                FlowSemanticsOutput::Collect(&mut *state.semantics_buf)
            } else {
                FlowSemanticsOutput::Skip
            },
        );
        if matches!(scope, FlowScope::GraphOnly | FlowScope::Full) {
            state.flow_graph_ready = PassState::Loaded;
        }
        if matches!(scope, FlowScope::NodesOnly | FlowScope::Full) {
            state.flow_nodes_ready = PassState::Loaded;
        }
        if piggyback {
            state.semantics_ready = PassState::Loaded;
        }
    }

    /// Runs any unloaded lazy passes required by `view` and borrows a `TypeScriptFile`.
    fn open_view<'v>(
        &self,
        state: &'v mut TypeScriptWalkState<'_, S::Projection>,
        view: LazyView,
    ) -> TypeScriptFile<'v> {
        match view {
            LazyView::Syntax => {}
            LazyView::Semantics => self.ensure_semantics(state),
            LazyView::FlowGraph => self.ensure_flow(state, FlowNeed::Graph),
            LazyView::FlowNodes => self.ensure_flow(state, FlowNeed::Nodes),
            LazyView::Patterns => self.ensure_patterns(state),
            LazyView::SourceLocation => {
                let readable = self.ports.syntax.readable(state.script.text);
                if CarrierPresence::from((state.table, state.script.text, readable, state.decoded))
                    == CarrierPresence::Present
                {
                    self.ensure_patterns(state);
                }
            }
        }
        TypeScriptFile {
            table: state.table,
            source: state.source,
            file: state.file,
            model: state.model,
            semantics: matches!(view, LazyView::Semantics).then_some(&*state.semantics_buf),
            flow: matches!(view, LazyView::FlowGraph | LazyView::FlowNodes)
                .then_some(&*state.flow_buf),
            patterns: (matches!(view, LazyView::Patterns)
                || (matches!(view, LazyView::SourceLocation)
                    && state.patterns_ready == PassState::Loaded))
                .then_some(&*state.patterns_buf),
            decoded: state.decoded,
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
                let mut view = self.open_view(file, LazyView::$with);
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

impl<S, E, H, N, I, L, F, R, K, T, M, Q> FillersServicePort
    for WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M, Q>>
where
    L: Send + Sync + 'static,
    S: SyntaxOutboundPort + SyntaxReadServicePort<I, Scratch = ParserScratch<S::Projection>>,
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
        = TypeScriptWalkState<'f, S::Projection>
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
