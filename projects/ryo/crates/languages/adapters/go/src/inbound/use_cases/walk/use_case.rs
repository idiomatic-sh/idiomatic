//! The provider recognizes Go files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! The walk reads `go.mod` directly and uses the syntax port for Go source files.

use super::readers::fills::interface::FillsServicePort;
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::file_view::types::{GoFile, GoFillScratch, GoWalkFile, WalkedTree};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::language::types::GoFileKind;
use crate::domain::modfile::interface::ModfileServicePort;
use crate::domain::modfile::interface::ModuleReadServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::roles::interface::RolesServicePort;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::types::{Kind, kind_of};
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::GoPoint;
use ryo_language::AbsenceCause;
use ryo_language::Count;
use ryo_language::CountName;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Expansions;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::OptionalCapability;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::UnknownName;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::fillers::interface::FileNotes;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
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
use ryo_language::connection::types::ProjectUse;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as WalkScratch;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as WalkUseCase;
use strum::EnumCount as _;
/// Worker that retains the caller's ports across files.
pub(super) struct WalkProviderService<P> {
    /// Parser, relation services and vocabulary selected at the provider edge.
    ports: P,
}

impl<P> WalkProviderService<P> {
    /// Bind the ports once when the provider opens a worker.
    #[must_use = "the worker owns its bound ports"]
    pub(super) const fn new(ports: P) -> Self {
        Self { ports }
    }
}

impl<S, N, I, L, F, R, K, M, Y, Q> WalkProviderService<WalkPorts<S, N, I, L, F, R, K, M, Y, Q>>
where
    I: Instruments,
    S: SyntaxReadServicePort<I>,
    N: NotesOutboundPort,
    F: FactNotesServicePort,
{
    /// Extracts and encodes the file's project note into `out` for Go source files.
    fn write_notes(&self, file: &GoFile<'_>, out: &mut Bytes) {
        if file.file_kind != GoFileKind::Module {
            let note = self.ports.notes.facts.noted(&file.tree);
            self.ports.notes.codec.write(&note, out);
        }
    }
}

/// Collaborators lent together when a walk is asked for project notes.
#[derive(Debug)]
pub(crate) struct WalkNotes<N, F> {
    /// Extract the imports from the file view.
    pub(crate) facts: F,
    /// Serialize those facts into the project note.
    pub(crate) codec: N,
}

/// Collaborators injected into the Go walk use case.
pub(super) struct WalkPorts<S, N, I, L, F, R, K, M, Y, Q>
where
    I: Instruments,
    S: SyntaxReadServicePort<I>,
{
    /// Assigns grammar roles once the complete tree is available.
    pub(crate) fields: K,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Parser for module manifests.
    pub(crate) modfile: M,
    /// Syntax and field vocabulary for the selected worker.
    pub(crate) vocabulary: Y,

    /// Creates one set of reusable buffers per admitted worker.
    pub(super) scratch: Q,
    /// Syntax parser adapter.
    pub(super) syntax: S,
    /// Delegate catalog reads to the service bound at worker construction.
    pub(crate) fills: R,
    /// Per-file project note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, F>,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

/// Per-worker scratch buffers kept from file to file by the Go walk.
#[derive(Debug, Default)]
pub(crate) struct GoBuffers<S> {
    /// Syntax adapter reusable parser and intermediate buffers.
    pub(super) syntax: S,
    /// Reusable fill buffers (`line_starts`, `dotted`).
    pub(super) fill: GoFillScratch,
}

/// Maximum line-start offset capacity retained in `GoFillScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum dotted-name assembly byte capacity retained in `GoFillScratch` across files (`4 KiB`).
const SOFT_CAP_DOTTED_BYTES: usize = 4 * 1024;

impl<S, N, I, L, F, R, K, M, Y, Q> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, N, I, L, F, R, K, M, Y, Q>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxReadServicePort<I, Scratch: WalkScratch>,
    Q: BuffersServicePort,
    N: NotesOutboundPort + 'static,
    R: FillsServicePort<I>,
    K: RolesServicePort + Send + Sync + 'static,
    M: ModfileServicePort + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactNotesServicePort,
    I: Instruments,
{
    type Scratch = Q::Storage<GoBuffers<S::Scratch>>;
    fn parser_scratch(&self) -> Self::Scratch {
        let clear: fn(&mut GoBuffers<S::Scratch>) = |buffers| {
            buffers.syntax.reset_after_file();
            let GoFillScratch {
                line_starts,
                dotted,
            } = &mut buffers.fill;
            line_starts.clear();
            if line_starts.capacity() > SOFT_CAP_LINE_STARTS {
                line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
            }
            dotted.0.clear();
            if dotted.0.capacity() > SOFT_CAP_DOTTED_BYTES {
                dotted.0.shrink_to(SOFT_CAP_DOTTED_BYTES);
            }
        };
        Q::Storage::from((
            self.ports.scratch.clone(),
            GoBuffers {
                syntax: self.ports.syntax.scratch(),
                fill: GoFillScratch::default(),
            },
            clear,
        ))
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, Tree, Self, V>;

    const KIND_COUNT: Count = Count(Node::COUNT + Token::COUNT + Extra::COUNT);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from(NO_CONFIGURATION)
    }

    /// The engine's reader of an element table writes a row for every element, those of embedded trees too; Go has no embedded tree.
    fn includes_expansions(&self, relation: Relation) -> Expansions {
        if relation == Relation::SourceLocation {
            Expansions::Included
        } else {
            Expansions::Excluded
        }
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        self.ports.language.recognizes(path)
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        SKIPS
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        UNKNOWN_REASONS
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

impl<S, N, I, L, F, R, K, M, Y, Q, V, Tree> WalkUseCase
    for WalkUseCaseImpl<'_, Tree, WalkProviderService<WalkPorts<S, N, I, L, F, R, K, M, Y, Q>>, V>
where
    Tree: TreeRead,
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxReadServicePort<I, Scratch: WalkScratch>,
    Q: BuffersServicePort,
    N: NotesOutboundPort + 'static,
    R: FillsServicePort<I>,
    K: RolesServicePort + Send + Sync + 'static,
    M: ModfileServicePort + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactNotesServicePort,
    I: Instruments,
    V: ParsedVisitServicePort<WalkProviderService<WalkPorts<S, N, I, L, F, R, K, M, Y, Q>>>,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = self.scratch.as_mut();
        let file_kind = GoFileKind::from(request.path);
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(GoPoint::Syntax));
            let syntax_result = if file_kind == GoFileKind::Module {
                M::Reader::from((&provider.ports.modfile, &mut *tree)).read(request.source);
                Ok(())
            } else {
                S::Reader::from((&provider.ports.syntax, &mut *tree, &mut scratch.syntax))
                    .read(&request)
            };
            provider.ports.instruments.leave(start, &[]);
            syntax_result?;
        }
        // Go source roles are complete before the parser releases its scanner.
        // Only module files bypass that reader.
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(GoPoint::Tree));
            let classified = if request.fields == FieldRequest::Unwanted {
                Count::from(0_usize)
            } else if file_kind == GoFileKind::Module {
                let mut fields = tree.take_fields();
                let count = provider.ports.fields.classify(
                    &WalkedTree {
                        lexical: None,
                        table: tree.as_ref(),
                        source: request.source,
                        file: request.file,
                    },
                    &mut fields.0,
                );
                tree.publish_fields(fields);
                count
            } else {
                FileSummary::from(tree.as_ref()).elements
            };
            provider.ports.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: u64::try_from(usize::from(classified))
                        .unwrap_or(u64::MAX)
                        .into(),
                }],
            );
        }
        let start = provider
            .ports
            .instruments
            .enter(PointName::from(GoPoint::Finished));
        let view = GoFile::from((
            WalkedTree {
                lexical: None,
                table: tree.finished().as_ref(),
                source: request.source,
                file: request.file,
            },
            &mut scratch.fill,
            file_kind,
        ));
        provider.ports.instruments.leave(start, &[]);
        let built = view.tree.table;
        let mut file = GoWalkFile { file: view };
        self.visit.visit(ParsedFile {
            tree: built,
            request,
            model: &mut file,
        });
        Ok(())
    }
}

/// Delegate each whole-relation fill to its worker-owned reader.
macro_rules! forward {
    ($( $module:ident: $relation:ident; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                self.ports.fills.$module(&mut file.file, words, demand, rows)
            }
        )*
    };
}

/// Generates absent `FillersServicePort` methods returning the relation's static `AbsenceCause`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
                &self,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

/// Relations Go does not fill in `FillersServicePort` (manifest and filesystem relations are answered elsewhere).
macro_rules! each_absent {
    ($callback:ident) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            annotation_evaluation: AnnotationEvaluation => NotYetRead;
            attribute_path: AttributePath => NotYetRead;
            binding_event: BindingEvent => NotYetRead;
            binding_read: BindingRead => NotYetRead;
            binding_resolution: BindingResolution => NotYetRead;
            binding_shadow: BindingShadow => NotYetRead;
            binding_use: BindingUse => NotYetRead;
            brace_format_field: BraceFormatField => NotYetRead;
            brace_format_parse: BraceFormatParse => NotYetRead;
            bytes_literal: BytesLiteral => NotYetRead;
            compiler_feature: CompilerFeature => NotYetRead;
            constant_key: ConstantKey => NotYetRead;
            decorates: Decorates => NoSuchConstruct;
            document_link: DocumentLink => NotYetRead;
            embedded_expression: EmbeddedExpression => NotYetRead;
            expression_shape: ExpressionShape => NotYetRead;
            expression_type: ExpressionType => NotYetRead;
            file_package: FilePackage => NotYetRead;
            filesystem_executable: FilesystemExecutable => NotYetRead;
            filesystem_file: FilesystemFile => NotYetRead;
            filesystem_line: FilesystemLine => NotYetRead;
            filesystem_line_count: FilesystemLineCount => NotYetRead;
            filesystem_read_failure: FilesystemReadFailure => NotYetRead;
            flow_block: FlowBlock => NotYetRead;
            flow_edge: FlowEdge => NotYetRead;
            flow_member: FlowMember => NotYetRead;
            flow_step: FlowStep => NotYetRead;
            format_field: FormatField => NotYetRead;
            format_parse: FormatParse => NotYetRead;
            format_specification: FormatSpecification => NotYetRead;
            function_terminal: FunctionTerminal => NotYetRead;
            identifier: Identifier => NotYetRead;
            impl_block: ImplBlock => NotYetRead;
            implicit_symbol: ImplicitSymbol => NotYetRead;
            interpolated_string_literal: InterpolatedStringLiteral => NotYetRead;
            language_target: LanguageTarget => NotYetRead;
            literal_expression_parse: LiteralExpressionParse => NotYetRead;
            literal_properties: LiteralProperties => NotYetRead;
            lookup_scope: LookupScope => NotYetRead;
            manifest_diagnostic: ManifestDiagnostic => NotYetRead;
            module_identity: ModuleIdentity => NotYetRead;
            numeric_literal: NumericLiteral => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            pattern_child: PatternChild => NotYetRead;
            pattern_parse: PatternParse => NotYetRead;
            pattern_syntax: PatternSyntax => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            qualified_name: QualifiedName => NotYetRead;
            raw_format_field: RawFormatField => NotYetRead;
            raw_format_segment: RawFormatSegment => NotYetRead;
            sequence_element: SequenceElement => NoSuchConstruct;
            source_dependency: SourceDependency => NotYetRead;
            standard_library_import: StandardLibraryImport => NotYetRead;
            token_link: TokenLink => NotYetRead;
            type_bound: TypeBound => NotYetRead;
            visibility: Visibility => NoSuchConstruct;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}

/// Computes `FileCompleteness` for one Go file from its finished syntax tree.
fn file_completeness(file: &GoFile<'_>) -> FileCompleteness {
    let said = if usize::from(FileSummary::from(file.tree.table).errors) == 0 {
        SyntaxCompleteness::Complete
    } else {
        SyntaxCompleteness::Incomplete
    };
    FileCompleteness {
        syntax: said,
        lexical: said,
    }
}

/// Computes `FillCompleteness` for one Go file: complete iff syntax is complete.
fn file_fills_are_complete(file: &GoFile<'_>) -> FillCompleteness {
    if file_completeness(file).syntax == SyntaxCompleteness::Complete {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Reports whether tokens of `kind` carry their source text as a spelled word.
fn go_spells(kind: KindBits) -> TextCarriage {
    if matches!(
        kind_of(kind),
        Kind::Token(_)
            | Kind::Extra(
                Extra::Whitespace
                    | Extra::Error
                    | Extra::ModWord
                    | Extra::ModLParen
                    | Extra::ModRParen
                    | Extra::ModComment
            )
    ) {
        TextCarriage::Carries
    } else {
        TextCarriage::Omitted
    }
}

impl<S, N, I, L, F, R, K, M, Y, Q> FillersServicePort
    for WalkProviderService<WalkPorts<S, N, I, L, F, R, K, M, Y, Q>>
where
    L: Send + Sync + 'static,
    S: SyntaxReadServicePort<I>,
    Q: BuffersServicePort,
    N: NotesOutboundPort + 'static,
    R: FillsServicePort<I>,
    K: RolesServicePort + Send + Sync + 'static,
    M: ModfileServicePort + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactNotesServicePort,
    I: Instruments,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = GoWalkFile<'f>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(forward);
    each_absent!(absent);

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        file_completeness(&file.file)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.ports.fills.coverage(relation)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        file_fills_are_complete(&file.file)
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    /// The packages a source imports; a module's `go.mod` imports none, and leaves no note.
    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|worker, file, out| {
            worker.write_notes(&file.file, out);
        })
    }

    /// Go renders no expression: it has none.
    /// An element that is a leaf holds its text as its word.
    fn spells(&self, kind: KindBits) -> TextCarriage {
        go_spells(kind)
    }

    /// Go's names for the run: every kind at its code and every field at its code, as the walk writes them into the tree.
    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}
