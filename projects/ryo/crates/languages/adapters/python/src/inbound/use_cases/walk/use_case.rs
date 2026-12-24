//! The provider recognizes Python files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
use super::constants::PYTHON_SOURCE_WORD_COLUMNS;
use super::readers::IndexedGuard;
use super::readers::fills::interface::FillsServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::indent_region::interface::IndentProjectionServicePort as _;
use crate::domain::indent_region::interface::IndentRegionServicePort;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use ryo_language::connection::concepts::fillers::types::SyntaxRendering;

use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::model_view::types::{
    Analysed, FillBuffers, ParsedModule, PythonScratch, PythonWalkScratch, PythonWalkState,
    WalkFileState,
};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{WalkedAstView, Wholeness};
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::domain::rendering::interface::RenderingServicePort;
use crate::domain::standard_format_spec::interface::StandardFormatSpecServicePort;

use crate::domain::standard_library::types::{ReleaseCatalog, TargetVersion};
use crate::domain::syntax::types as syntax_types;
use crate::domain::tokens::types::Token;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::ParsedModuleServicePort as _;

use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::types::{PythonPoint, PythonWalk};
use core::cell::OnceCell;
use ryo_language::author::types::{
    ByteSlice, Bytes, FixedNames, SourcePath, SyntaxCompleteness, ValidatedSource,
};
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort, NamedFills, SyntaxRenderer, SyntaxWriter,
};
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    Coverage, FieldRequest, FileCompleteness, FileRelation, Fill, FillCompleteness, FillExtent,
    ProjectUse, Recognition, WalkRequest,
};
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort as WalkUseCase,
};
use ryo_language::{
    AbsenceCause, BraceFormatField, BraceFormatParse, Count, CountName, Demand, Dictionary,
    Expansions, FileColumns, FileSummary, FormatField, FormatParse, FormatSpecification,
    Instruments, KindBits, LiteralExpressionParse, MeasurementCount, NameText, OptionalCapability,
    PointName, RawFormatField, RawFormatSegment, Relation, RelationsItem, RowsServicePort as Rows,
    SyntaxAcceptance, TableFillServicePort as TableFill, TextCarriage, TokenDemand,
    TreeReadServicePort as TreeRead, UnknownName,
};
use strum::EnumCount as _;

/// Delegate each relation request to its worker-bound reader.
macro_rules! forward {
    ($view:ty; $( $module:ident: $relation:ident => $contract:ident; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                self.direct().fills.$module::<$view>(self.indexed(file), words, demand, rows)
            }
        )*
    };
}

/// Whether `text` is a valid Python identifier (`XID_Start` or `_`, then `XID_Continue`).
pub(super) struct Identifier(pub(super) WordForm);
impl From<NameText<'_>> for Identifier {
    fn from(text: NameText<'_>) -> Self {
        let mut chars = <&str>::from(text).chars();
        let valid = chars
            .next()
            .is_some_and(|ch| ch == '_' || unicode_ident::is_xid_start(ch))
            && chars.all(unicode_ident::is_xid_continue);
        Self(if valid {
            WordForm::Identifier
        } else {
            WordForm::NotIdentifier
        })
    }
}

/// Collaborators lent together when a walk is asked for project notes.
#[derive(Debug)]
pub(crate) struct WalkNotes<N, E> {
    /// Extract the imports from the file view.
    pub(crate) facts: E,
    /// Serialize those facts into the project note.
    pub(crate) codec: N,
}

/// The Python worker keeps the provider's chosen ports for every file in the walk.
pub(super) struct WalkProviderService<P> {
    /// The selected worker ports.
    ports: P,
}

impl<P> WalkProviderService<P> {
    /// Bind the selected ports once for the lifetime of the worker.
    #[must_use = "the worker owns its bound ports"]
    pub(super) const fn new(ports: P) -> Self {
        Self { ports }
    }
}

/// The ports the walk calls, which the edge injects.
pub(super) struct WalkPorts<
    S,
    Z,
    N,
    I: Instruments,
    B,
    F,
    L,
    A,
    E,
    R,
    D,
    P,
    T,
    U,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
> {
    /// Reset policy selected before this worker admits files.
    pub(super) buffers: Q,
    /// Worker projection for formats.
    pub(crate) formats: D,
    /// Worker projection for raw fields.
    pub(crate) raw_fields: P,
    /// Worker projection for literal parses.
    pub(crate) literal_parses: T,
    /// Interpolation rows for the standard format grammar.
    pub(crate) spelling: H,
    /// Worker interpolation projection.
    pub(crate) fstrings: M,
    /// Readers shared by direct and lazy file views.
    pub(crate) direct: PythonWalk<I, R, U, J, G, Y, K>,

    /// Native file recognition, bound at provider construction.
    pub(crate) language: A,

    /// The parser adapter.
    pub(crate) syntax: S,
    /// Zero-shadow-tree native syntax fact adapter.
    pub(crate) syntax_tree: Z,
    /// The per-file note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, E>,
    /// The brace-format parser adapter.
    pub(crate) brace_format: B,
    /// The percent-format parser adapter.
    pub(crate) format_syntax: F,
    /// The string-annotation literal expression parser adapter.
    pub(crate) literal_expression: L,
}

impl Default for PythonWalkScratch {
    /// A worker's buffers, born with the fixed names the language states for the run: its fillers write each by its handle,
    /// the same word in every file, so no word is forgotten when a file begins.
    fn default() -> Self {
        let mut file = PythonScratch::default();
        file.model.words.get_mut().fixed.declared =
            FixedNames::from(super::constants::FIXED_CATALOG).0;
        Self {
            file,
            buffers: FillBuffers::default(),
        }
    }
}

impl<
    S,
    Z,
    N,
    I,
    B,
    F,
    L,
    A,
    E,
    U: IndentRegionServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    D: FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
    P: RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
    Y: SyntaxServicePort + Send + Sync + 'static,
> WalkProviderServicePort
    for WalkProviderService<
        WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
    >
where
    E: FactNotesServicePort,
    A: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
    Z: Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
{
    type Scratch = Q::Storage<PythonWalkScratch>;
    fn parser_scratch(&self) -> Self::Scratch {
        self.ports.buffers.parser_scratch()
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, Tree, Self, V>;

    const KIND_COUNT: Count = Count(Node::COUNT + Token::COUNT + Extra::COUNT);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[OptionalCapability::ModuleIdentity]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        self.ports.syntax.settings().into()
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        match relation {
            Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::CallArgument
            | Relation::ConstantKey
            | Relation::EmbeddedExpression
            | Relation::ExpressionShape
            | Relation::ExpressionType
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::Identifier
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
            | Relation::NumericLiteral
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SourceLocation
            | Relation::StringLiteral => Expansions::Included,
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
            | Relation::BytesLiteral
            | Relation::Comment
            | Relation::CompilerFeature
            | Relation::Decorates
            | Relation::Defines
            | Relation::Directive
            | Relation::DocumentLink
            | Relation::Entry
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
            | Relation::Function
            | Relation::FunctionTerminal
            | Relation::ImplBlock
            | Relation::ImplicitSymbol
            | Relation::Inherits
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LookupScope
            | Relation::ManifestDiagnostic
            | Relation::Mapping
            | Relation::ModuleIdentity
            | Relation::PackageDependency
            | Relation::Parameter
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::PatternSyntax
            | Relation::ProjectNamespaceMembership
            | Relation::Prose
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::SequenceElement
            | Relation::SourceDependency
            | Relation::StandardLibraryImport
            | Relation::StaticCall
            | Relation::StaticImport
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
        &[INDENT_REGION]
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        self.ports.language.recognizes(path)
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        crate::domain::language::constants::SKIPS
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            columns: PYTHON_SOURCE_WORD_COLUMNS,
        }
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out) {
            *slot = Identifier::from(*text).0;
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        crate::domain::language::constants::UNKNOWN_REASONS
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Reads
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

impl<
    S,
    Z,
    N,
    I,
    B,
    F,
    L,
    A,
    E,
    U: IndentRegionServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    D: FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
    P: RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
    Tree: TreeRead,
    V,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
    Y: SyntaxServicePort + Send + Sync + 'static,
> WalkUseCase
    for WalkUseCaseImpl<
        '_,
        Tree,
        WalkProviderService<
            WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
        >,
        V,
    >
where
    E: FactNotesServicePort,
    A: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
    Z: Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
    V: ParsedVisitServicePort<
        WalkProviderService<
            WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
        >,
    >,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = self.scratch.as_mut();
        let mut elements_written = 0_u64;
        let syntax_mark = provider
            .ports
            .direct
            .instruments
            .enter(PointName::from(PythonPoint::WalkSyntax));
        scratch.file.model.target =
            TargetVersion::from(provider.ports.syntax.settings().target_version());
        let result = (|| {
            let mut reader = S::Session::from((&provider.ports.syntax, tree, &mut scratch.file));
            // Python relation readers use grammar fields even when the caller omits them.
            reader.read(&WalkRequest {
                fields: FieldRequest::Wanted,
                ..request
            })?;
            let ParsedModule {
                table: finalized,
                ast: walked_ast,
                model,
                built: file_built,
            } = reader.parsed()?;
            elements_written = u64::try_from(usize::from(FileSummary::from(finalized).elements))
                .unwrap_or(u64::MAX);
            let target = model.target;
            let text = if let Some(text) = &walked_ast.recovered {
                text.0.as_str()
            } else {
                let checked = ValidatedSource::from(request.source);
                let prefix = <&str>::from(&checked);
                if prefix.len() != <&[u8]>::from(request.source).len() {
                    return Err(WalkError::Library);
                }
                prefix
            };
            let mut walk_file = PythonWalkState {
                file: WalkFileState {
                    table: finalized,
                    ast: walked_ast,
                    text: NameText::from(text),
                    file_id: request.file,
                    target,
                    model,
                    built: file_built,
                    analysed: Analysed::default(),
                    buffers: &mut scratch.buffers,
                },
                typed: OnceCell::new(),
            };
            self.visit.visit(ParsedFile {
                tree: finalized,
                request,
                model: &mut walk_file,
            });
            Ok(())
        })();
        provider.ports.direct.instruments.leave(
            syntax_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_ELEMENTS),
                value: elements_written.into(),
            }],
        );
        result
    }
}

/// Shared completeness body.
impl From<Wholeness> for FileCompleteness {
    fn from(completeness: Wholeness) -> Self {
        FileCompleteness {
            syntax: completeness.syntax,
            lexical: completeness.lexical,
        }
    }
}
/// Shared fill-completeness body without eagerly building deferred semantic parts.
///
/// Strictly flow-independent: checks only syntax completeness and standard-library target verification.
/// Per-relation flow partiality (`FlowState::Incomplete`) is reported lazily via `rows.partial(...)`
/// when a flow-dependent relation is actually filled.
pub(super) struct FillQuality(pub(super) Wholeness, pub(super) TargetVersion);
impl From<FillQuality> for FillCompleteness {
    fn from(FillQuality(completeness, target): FillQuality) -> Self {
        let complete = completeness.syntax == SyntaxCompleteness::Complete
            && ReleaseCatalog::from(target).0.is_some();
        if complete {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }
}
impl<
    S,
    Z,
    N,
    I: Instruments,
    B,
    F,
    L,
    A,
    E,
    R,
    D,
    P,
    T,
    U,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
    Y: SyntaxServicePort + Send + Sync + 'static,
> WalkProviderService<WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>>
{
    /// Readers shared by lazy and direct views.
    const fn direct(&self) -> &PythonWalk<I, R, U, J, G, Y, K> {
        &self.ports.direct
    }

    /// Lazily materialize the pre-order typed node index for `source` and return a scoped guard.
    fn indexed<'a>(&self, source: &'a mut PythonWalkState<'_>) -> IndexedGuard<'a> {
        let index = source.typed.get_or_init(|| {
            self.direct()
                .nodes
                .index_ast(WalkedAstView::from(source.file.ast))
        });
        IndexedGuard::from_index(&mut source.file, index)
    }

    /// Extracts and encodes the file's project note into `out`.
    fn write_notes(
        &self,
        state: &mut PythonWalkState<'_>,
        tree: &FileColumns,
        bytes: ByteSlice<'_>,
        out: &mut Bytes,
    ) where
        E: FactNotesServicePort,
        N: NotesOutboundPort,
    {
        let target = self.indexed(state);
        let note = self
            .ports
            .notes
            .facts
            .noted_walk(&target.syntax, tree, bytes);
        self.ports.notes.codec.write(&note, out);
    }
}

impl<
    S,
    Z,
    N,
    I,
    B,
    F,
    L,
    A,
    E,
    U: IndentRegionServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    D: FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
    P: RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
    Y: SyntaxServicePort + Send + Sync + 'static,
>
    SyntaxRenderer<
        WalkProviderService<
            WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
        >,
    >
    for WalkProviderService<
        WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
    >
where
    E: FactNotesServicePort,
    A: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
    Z: Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
{
    type Callback = SyntaxWriter<Self>;
    const RENDER: SyntaxRendering<SyntaxWriter<Self>> =
        SyntaxRendering::Supported(|worker, file, request, words| {
            let renderer = &worker.direct().renderer;
            let target = worker.indexed(file);
            Ok(renderer.render_file(&target.syntax, &request, words))
        });
}

impl<
    S,
    Z,
    N,
    I,
    B,
    F,
    L,
    A,
    E,
    U: IndentRegionServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    D: FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
    P: RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
    Y: SyntaxServicePort + Send + Sync + 'static,
> FillersServicePort
    for WalkProviderService<
        WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
    >
where
    E: FactNotesServicePort,
    A: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
    Z: Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.direct.instruments
    }
    type File<'f>
        = PythonWalkState<'f>
    where
        Self: 'f;

    type Renderer = Self;

    each_reader!(forward, IndexedGuard<'_>);
    each_absent!(absent);

    project! {
        |worker| (&worker.ports.brace_format, &worker.direct().nodes, &worker.ports.spelling, &worker.direct().literals, ());
        brace_format_parse: BraceFormatParse => whole fill_brace_parse;
        brace_format_field: BraceFormatField => whole fill_brace_field;
    }
    project! {
        |worker| (&worker.ports.format_syntax, &worker.ports.formats, &worker.direct().nodes, &worker.direct().literals);
        format_parse: FormatParse => whole fill_format_parse;
        format_field: FormatField => whole fill_format_field;
    }
    project! {
        |worker| (&worker.ports.brace_format, &worker.direct().nodes, &worker.ports.spelling, &worker.direct().literals, &worker.ports.fstrings);
        format_specification: FormatSpecification => whole fill_spec;
    }
    project! {
        |worker| (&worker.ports.literal_expression, &worker.ports.literal_parses, &worker.direct().nodes, &worker.direct().literals);
        literal_expression_parse: LiteralExpressionParse => whole fill_literal_expression_parse;
    }
    project! {
        |worker| (&worker.ports.format_syntax, &worker.ports.raw_fields, &worker.direct().nodes, &worker.direct().literals, &worker.ports.spelling);
        raw_format_segment: RawFormatSegment => keyed fill_raw_segment;
        raw_format_field: RawFormatField => whole fill_raw_field;
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        file.file.ast.completeness.into()
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.direct().fills.coverage(relation)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        FillQuality(file.file.ast.completeness, file.file.target).into()
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Provider(|worker, file, request, out| {
            if !request.relations.iter().any(|rel| **rel == INDENT_REGION) {
                return request
                    .relations
                    .iter()
                    .map(|_| Err(WalkError::Unsupported))
                    .collect();
            }
            let indentation = &worker.direct().indentation;
            let target = &mut *worker.indexed(file);
            let mut results = Vec::with_capacity(request.relations.len());
            for (idx, relation) in request.relations.iter().enumerate() {
                if **relation == INDENT_REGION {
                    if let Some(sink) = out.get_mut(idx) {
                        results.push(Ok(U::Projection::from((indentation, &mut **sink)).fill(
                            &target.syntax,
                            &mut target.buffers.regions,
                            &mut target.buffers.open_regions,
                            request.words,
                        )));
                    } else {
                        results.push(Err(WalkError::Unsupported));
                    }
                } else {
                    results.push(Err(WalkError::Unsupported));
                }
            }
            results
        })
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromSource(|worker, file, tree, bytes, out| {
            worker.write_notes(file, tree, bytes, out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        syntax_types::kind_of(kind).into()
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.direct.vocabulary.vocabulary()
    }
}

impl<
    S,
    Z,
    N,
    I: Instruments,
    B,
    F,
    L,
    A,
    E,
    R,
    D,
    P,
    T,
    U,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
> SyntaxTreeProviderServicePort
    for WalkProviderService<
        WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
    >
where
    Z: SyntaxTreeOutboundPort,
{
    type Storage = Z::Storage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TreeSessionService<'a, Z, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.ports.syntax_tree.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        self.ports.direct.vocabulary.vocabulary()
    }
}

impl<
    S,
    Z,
    N,
    I: Instruments,
    B,
    F,
    L,
    A,
    E,
    R,
    D,
    P,
    T,
    U,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
> ryo_language::walk::concepts::policy::interface::PolicyServicePort
    for WalkProviderService<
        WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
    >
{
    type Facts = ();

    fn prepare(
        &self,
        _source: ByteSlice<'_>,
        _annotations: &[ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation],
        _facts: &mut Self::Facts,
    ) {
    }

    fn decide(
        &self,
        _facts: &Self::Facts,
        _request: ryo_language::walk::concepts::syntax_stream::schema::SuppressionRequest<'_>,
    ) -> ryo_language::walk::concepts::syntax_stream::schema::Disposition {
        ryo_language::walk::concepts::syntax_stream::schema::Disposition::Publish
    }
}

/// Borrowed tree session forwarding directly to `SyntaxTreeOutboundPort`.
pub(super) struct TreeSessionService<'a, Z, C>
where
    Z: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort + 'a,
{
    /// Underlying native tree session.
    inner: Z::Session<'a, C>,
}

impl<
    'a,
    S,
    Z,
    N,
    I: Instruments,
    B,
    F,
    L,
    A,
    E,
    R,
    D,
    P,
    T,
    U,
    H: NameBatchServicePort,
    J: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    K: RenderingServicePort<Instruments = I> + Send + Sync + 'static,
    M: StandardFormatSpecServicePort + Send + Sync + 'static,
    Q: BuffersServicePort,
    C,
>
    From<(
        &'a WalkProviderService<
            WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
        >,
        &'a mut C,
        &'a mut Z::Storage,
    )> for TreeSessionService<'a, Z, C>
where
    Z: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort + 'a,
{
    fn from(
        (worker, consumer, storage): (
            &'a WalkProviderService<
                WalkPorts<S, Z, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>,
            >,
            &'a mut C,
            &'a mut Z::Storage,
        ),
    ) -> Self {
        Self {
            inner: Z::Session::from((&worker.ports.syntax_tree, consumer, storage)),
        }
    }
}

impl<'a, Z, C> SyntaxTreeSessionServicePort for TreeSessionService<'a, Z, C>
where
    Z: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort + 'a,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        flow: ryo_language::walk::concepts::syntax_tree::schema::FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.inner.open_tree(file, source, demand, flow)
    }
}
