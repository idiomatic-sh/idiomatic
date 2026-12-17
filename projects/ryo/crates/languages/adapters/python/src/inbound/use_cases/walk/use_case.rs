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
use crate::inbound::use_cases::walk::readers::ProjectionReader;

use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::model_view::types::{Analysed, FillBuffers, ParsedModule, PythonScratch};
use crate::domain::model_view::types::{PythonWalkFile, PythonWalkScratch};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Wholeness;
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::domain::rendering::interface::RenderingServicePort;
use crate::domain::standard_format_spec::interface::StandardFormatSpecServicePort;

use crate::domain::standard_library::types::{ReleaseCatalog, TargetVersion};
use crate::domain::syntax::types as syntax_types;
use crate::domain::tokens::types::Token;
use crate::inbound::use_cases::walk::readers::brace_format::composition::BraceFormatReader;
use crate::inbound::use_cases::walk::readers::format::composition::FormatReader;
use crate::inbound::use_cases::walk::readers::format_specification::composition::FormatSpecificationReader;
use crate::inbound::use_cases::walk::readers::literal_expression::composition::LiteralExpressionReader;
use crate::inbound::use_cases::walk::readers::raw_format::composition::RawFormatReader;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::ParsedModuleServicePort as _;

use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::types::{PythonPoint, PythonWalk};
use core::cell::OnceCell;
use ryo_language::AbsenceCause;
use ryo_language::BraceFormatField;
use ryo_language::BraceFormatParse;
use ryo_language::Count;
use ryo_language::CountName;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Expansions;
use ryo_language::FileSummary;
use ryo_language::FormatField;
use ryo_language::FormatParse;
use ryo_language::FormatSpecification;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::LiteralExpressionParse;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::OptionalCapability;
use ryo_language::PointName;
use ryo_language::RawFormatField;
use ryo_language::RawFormatSegment;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::UnknownName;
use ryo_language::author::types::FixedNames;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::fillers::interface::FileNotes;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::interface::SyntaxRenderer;
use ryo_language::connection::concepts::fillers::interface::SyntaxWriter;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::ProjectUse;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as WalkUseCase;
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
                self.direct().fills.$module::<$view>(file, words, demand, rows)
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
    pub(crate) ports: P,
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
    for WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>>
where
    E: FactNotesServicePort,
    A: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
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
            identifier: |texts, out| {
                for (text, slot) in texts.iter().zip(out) {
                    *slot = Identifier::from(*text).0;
                }
            },
            columns: PYTHON_SOURCE_WORD_COLUMNS,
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
        WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>>,
        V,
    >
where
    E: FactNotesServicePort,
    A: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
    V: ParsedVisitServicePort<
        WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>>,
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
            let text = match walked_ast.recovered.as_ref().map(|text| text.0.as_str()) {
                Some(text) => text,
                None => std::str::from_utf8(request.source.into())
                    .map_err(|_invalid_utf8| WalkError::Library)?,
            };
            let mut walk_file = PythonWalkFile {
                table: finalized,
                ast: walked_ast,
                text: NameText::from(text),
                file_id: request.file,
                target,
                model,
                built: file_built,
                analysed: Analysed::default(),
                buffers: &mut scratch.buffers,
                nodes: &provider.ports.direct.nodes,
                typed: OnceCell::new(),

                notes: &provider.ports.notes,
                brace_format: &provider.ports.brace_format,
                format_syntax: &provider.ports.format_syntax,
                literal_expression: &provider.ports.literal_expression,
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
> WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>>
{
    /// Readers shared by lazy and direct views.
    const fn direct(&self) -> &PythonWalk<I, R, U, J, G, Y, K> {
        &self.ports.direct
    }
}

impl<
    S,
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
        WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>>,
    > for WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>>
where
    E: FactNotesServicePort,
    A: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
{
    type Callback = SyntaxWriter<Self>;
    const RENDER: Option<SyntaxWriter<Self>> = Some(|worker, file, request, words| {
        let renderer = &worker.direct().renderer;
        let target = IndexedGuard::from(file);
        Ok(renderer.render_file(&target.syntax, &request, words))
    });
}

impl<
    S,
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
    for WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, H, J, G, Y, K, M, Q>>
where
    E: FactNotesServicePort,
    A: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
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
        = PythonWalkFile<'f, WalkNotes<N, E>, B, F, L, G>
    where
        Self: 'f;

    type Renderer = Self;

    each_reader!(forward, IndexedGuard<'_>);
    each_absent!(absent);

    project! {
        |worker,file| BraceFormatReader {
            spelling:&worker.ports.spelling,port:file.brace_format,
            nodes:&worker.direct().nodes,literals:&worker.direct().literals,
        };
        brace_format_parse: BraceFormatParse => whole fill_parse;
        brace_format_field: BraceFormatField => whole fill_field;
    }
    project! {
        |worker,file| FormatReader::new(file.format_syntax,&worker.ports.formats,&worker.direct().nodes,&worker.direct().literals);
        format_parse: FormatParse => whole fill_parse;
        format_field: FormatField => whole fill_field;
    }
    project! {
        |worker,file| FormatSpecificationReader {
            literals:&worker.direct().literals,spelling:&worker.ports.spelling,nodes:&worker.direct().nodes,port:file.brace_format,writer:&worker.ports.fstrings,
        };
        format_specification: FormatSpecification => whole fill_spec;
    }
    project! {
        |worker,file| LiteralExpressionReader::new(file.literal_expression,&worker.ports.literal_parses,&worker.direct().nodes,&worker.direct().literals);
        literal_expression_parse: LiteralExpressionParse => whole fill_parse;
    }
    project! {
        |worker,file| RawFormatReader {
            spelling:&worker.ports.spelling,writer:&worker.ports.raw_fields,port:file.format_syntax,nodes:&worker.direct().nodes,literals:&worker.direct().literals,
        };
        raw_format_segment: RawFormatSegment => keyed fill_segment;
        raw_format_field: RawFormatField => whole fill_field;
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        file.ast.completeness.into()
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.direct().fills.coverage(relation)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        FillQuality(file.ast.completeness, file.target).into()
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
            let target = &mut *IndexedGuard::from(file);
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
        FileNotes::FromSource(|_, file, tree, bytes, out| {
            let notes = file.notes;
            let target = IndexedGuard::from(file);
            let note = notes.facts.noted_walk(&target.syntax, tree, bytes);
            notes.codec.write(&note, out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        syntax_types::kind_of(kind).into()
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.direct.vocabulary.vocabulary()
    }
}
