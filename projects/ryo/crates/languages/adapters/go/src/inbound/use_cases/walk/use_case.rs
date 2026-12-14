//! The provider recognizes Go files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! The walk reads `go.mod` directly and uses the syntax port for Go source files.

use super::readers::fills::interface::FillsServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{GoFile, GoFillScratch, GoWalkFile};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::language::types::GoFileKind;
use crate::domain::modfile::interface::Modfile as _;
use crate::domain::modfile::service::ModfileService;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::roles::interface::ClassifyRoles;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::service::{kind_names, kind_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::GoPoint;
use ryo_language::walk::interface::{
    LanguageServicePort, WalkProviderServicePort, WalkScratch, WalkUseCase,
};
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FileCompleteness, Fill, FillCompleteness, Fillers,
    FixedNames, KindBits, NameText, NoSyntaxRenderer, RelationsItem, Rows, SyntaxCompleteness,
    TextCarriage, TreeText as _, WalkVocabulary,
};
use ryo_language::{
    Count, CountName, Expansions, FieldRequest, FileRelation, FileTreeWriter, Instruments,
    MeasurementCount, OptionalCapability, ParseConfigurationIdentity, ParsedFile,
    ParsedVisitServicePort, PointName, ProjectUse, Recognition, Relation, SkippedDirectory,
    SourcePath, SourceWords, UnknownName, WalkError, WalkRequest, count_from_le_bytes,
};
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

/// Collaborators lent together when a walk is asked for project notes.
#[derive(Debug)]
pub(crate) struct WalkNotes<N, F> {
    /// Extract the imports from the file view.
    pub(crate) facts: F,
    /// Serialize those facts into the project note.
    pub(crate) codec: N,
}

/// Collaborators injected into the Go walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, N, I, L, F, R, K, B>
where
    I: Instruments,
{
    /// Assigns grammar roles once the complete tree is available.
    pub(crate) fields: K,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Parser for module manifests.
    pub(crate) modfile: ModfileService<I>,
    /// Finish the tree and borrow the per-file buffers.
    pub(crate) views: B,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Delegate catalog reads to the service bound at worker construction.
    pub(crate) fills: R,
    /// Per-file project note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, F>,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

/// Per-worker scratch buffers kept from file to file by the Go walk.
#[derive(Debug, Default)]
pub(crate) struct GoScratch<S> {
    /// Syntax adapter reusable parser and intermediate buffers.
    pub(crate) syntax: S,
    /// Reusable fill buffers (`line_starts`, `dotted`).
    pub(crate) fill: GoFillScratch,
}

/// Maximum line-start offset capacity retained in `GoFillScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum dotted-name assembly byte capacity retained in `GoFillScratch` across files (`4 KiB`).
const SOFT_CAP_DOTTED_BYTES: usize = 4 * 1024;

impl<S: WalkScratch> WalkScratch for GoScratch<S> {
    fn reset_after_file(&mut self) {
        let Self {
            syntax,
            fill: GoFillScratch {
                line_starts,
                dotted,
            },
        } = self;
        syntax.reset_after_file();
        line_starts.clear();
        if line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }
        dotted.0.clear();
        if dotted.0.capacity() > SOFT_CAP_DOTTED_BYTES {
            dotted.0.shrink_to(SOFT_CAP_DOTTED_BYTES);
        }
    }
}

impl<S, N, I, L, F, R, K, B> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, N, I, L, F, R, K, B>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + 'static,
    N: NotesPort + 'static,
    R: FillsServicePort<I>,
    B: FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    K: ClassifyRoles + Send + Sync + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    type Scratch = GoScratch<S::Scratch>;
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, 'tree, Self, V>;

    const KIND_COUNT: Count =
        count_from_le_bytes((Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes());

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

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        UNKNOWN_REASONS
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

/// Walks a file with the provider and the caller's borrowed state.
pub(crate) struct WalkUseCaseImpl<'a, 'tree, W: WalkProviderServicePort, V> {
    /// Language services shared across files.
    provider: &'a W,
    /// Destination for the file's syntax tree.
    tree: &'a mut FileTreeWriter<'tree, W::Instruments>,
    /// Reusable per-file working storage.
    scratch: &'a mut W::Scratch,
    /// Consumer of the completed tree and parsed model.
    visit: &'a mut V,
}

impl<'a, 'tree, W: WalkProviderServicePort, V>
    From<(
        &'a W,
        &'a mut FileTreeWriter<'tree, W::Instruments>,
        &'a mut W::Scratch,
        &'a mut V,
    )> for WalkUseCaseImpl<'a, 'tree, W, V>
{
    fn from(
        (provider, tree, scratch, visit): (
            &'a W,
            &'a mut FileTreeWriter<'tree, W::Instruments>,
            &'a mut W::Scratch,
            &'a mut V,
        ),
    ) -> Self {
        Self {
            provider,
            tree,
            scratch,
            visit,
        }
    }
}

impl<S, N, I, L, F, R, K, B, V> WalkUseCase
    for WalkUseCaseImpl<'_, '_, WalkProviderService<WalkPorts<S, N, I, L, F, R, K, B>>, V>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + 'static,
    N: NotesPort + 'static,
    R: FillsServicePort<I>,
    B: FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    K: ClassifyRoles + Send + Sync + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
    V: ParsedVisitServicePort<WalkProviderService<WalkPorts<S, N, I, L, F, R, K, B>>>,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = &mut *self.scratch;
        let file_kind = GoFileKind::from(request.path);
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(GoPoint::Syntax));
            if file_kind == GoFileKind::Module {
                provider
                    .ports
                    .modfile
                    .read(request.source, &mut GoTreeWriter { builder: tree });
            } else {
                let bytes = <&[u8]>::from(request.source);
                provider
                    .ports
                    .syntax
                    .read(SyntaxSource(bytes), &mut scratch.syntax, tree);
            }
            provider.ports.instruments.leave(start, &[]);
        }
        // A role is read from the siblings, those after the element too: it is given once the tree is written.
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(GoPoint::Tree));
            let classified = if request.fields == FieldRequest::Wanted {
                provider
                    .ports
                    .fields
                    .classify(tree, request.source, request.file)
            } else {
                Count::from(0_usize)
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
        let view = provider.ports.views.open(
            crate::domain::file_view::types::WalkedTree {
                table: ryo_language::finished(tree),
                source: request.source,
                file: request.file,
            },
            &mut scratch.fill,
            file_kind,
        );
        provider.ports.instruments.leave(start, &[]);
        let built = view.tree.table;
        let mut file = GoWalkFile {
            file: view,
            notes: &provider.ports.notes,
        };
        self.visit.visit(ParsedFile {
            tree: built,
            request,
            model: &mut file,
        });
        Ok(())
    }
}

/// Delegate each whole-relation fill to its worker-owned reader.
macro_rules! written {
    ($( $module:ident: $relation:ident; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                self.ports.fills.$module(&mut file.file, words, demand, rows)
            }
        )*
    };
}

/// Generates absent `Fillers` methods returning the relation's static `AbsenceCause`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
                &self,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary<I>,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

/// Relations Go does not fill in `Fillers` (manifest and filesystem relations are answered elsewhere).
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
fn file_completeness(file: &GoFile<'_, impl Instruments>) -> FileCompleteness {
    let said = if usize::from(file.tree.table.syntax_error_count()) == 0 {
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
fn file_fills_are_complete(file: &GoFile<'_, impl Instruments>) -> FillCompleteness {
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

impl<S, N, I, L, F, R, K, B> Fillers for WalkProviderService<WalkPorts<S, N, I, L, F, R, K, B>>
where
    L: Send + Sync + 'static,
    S: Send + Sync + 'static,
    N: NotesPort + 'static,
    R: FillsServicePort<I>,
    B: FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    K: ClassifyRoles + Send + Sync + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = GoWalkFile<'f, WalkNotes<N, F>, I>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(written);
    each_absent!(absent);

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        file_completeness(&file.file)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.ports.fills.coverage(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        file_fills_are_complete(&file.file)
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    /// The packages a source imports; a module's `go.mod` imports none, and leaves no note.
    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|file, out| {
            if file.file.file_kind != GoFileKind::Module {
                let note = file.notes.facts.noted(&file.file.tree);
                file.notes.codec.write(&note, out);
            }
        })
    }

    /// Go renders no expression: it has none.
    /// An element that is a leaf holds its text as its word.
    fn spells(&self, kind: KindBits) -> TextCarriage {
        go_spells(kind)
    }

    /// Go's names for the run: every kind at its code and every field at its code, as the walk writes them into the tree.
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: kind_names(&self.ports.instruments),
            fields: self.ports.fields.vocabulary(),
            fixed: FixedNames(Vec::<NameText<'static>>::new()),
        }
    }
}
