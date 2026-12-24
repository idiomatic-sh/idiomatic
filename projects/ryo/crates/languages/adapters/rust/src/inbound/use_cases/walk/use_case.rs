//! The provider recognizes Rust files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
use crate::domain::syntax::constants::WARNINGS;
use crate::domain::syntax::types::{Directive, Level};
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::FileFacts;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_stream::schema::{Disposition, SuppressionRequest};
use ryo_language::{SuppressionKind, SyntaxProperty};

use super::readers::fills::interface::FillsServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::fact_extraction::interface::FactExtractionServicePort;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::RustFile;
use crate::domain::language::constants::COUNT_ELEMENTS;
use crate::domain::language::constants::SKIPS;
use crate::domain::mention::constants::MENTION;
use crate::domain::mention::interface::MentionServicePort;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::syntax::types::{Kind, ParserScratch};
use ryo_language::SyntaxAcceptance;
use ryo_language::TokenDemand;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::{Bytes, SourcePath, SyntaxCompleteness};
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort, NamedFills,
};
use ryo_language::connection::types::{
    Coverage, FieldRequest, FileCompleteness, FileRelation, FileRows, Fill, FillCompleteness,
    ProjectUse, Recognition, WalkRequest,
};
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort as WalkUseCase,
};
use ryo_language::{
    AbsenceCause, Count, CountName, Demand, Dictionary, Expansions, FileSummary, Instruments,
    KindBits, MeasurementCount, NameText, OptionalCapability, PointName, Position, Relation,
    RelationsItem, RowsServicePort as Rows, TableFillServicePort as TableFill, TextCarriage,
    TreeReadServicePort as TreeRead, UnknownName,
};

use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::types as syntax_types;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort as RustSyntaxOutboundPort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::types::RustPoint;

use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::file_view::types::RustScratch;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use strum::EnumCount as _;

/// Worker that retains the caller's ports across files.
#[derive(Debug)]
pub(super) struct WalkProviderService<P, Reset> {
    /// Parser, relation services and vocabulary selected at the provider edge.
    ports: P,
    /// Select retained state for this worker.
    reset: Reset,
}

impl<P, Reset> WalkProviderService<P, Reset> {
    /// Bind the ports once when the provider opens a worker.
    #[must_use = "the worker owns its bound ports"]
    pub(super) const fn new(ports: P, reset: Reset) -> Self {
        Self { ports, reset }
    }
}

/// Collaborators injected into the Rust walk use case.
#[derive(Debug)]
pub(super) struct WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y> {
    /// Splits the file for relation and note readers.
    pub(crate) files: V,
    /// Clears the per-file read indexes.
    pub(crate) model: D,
    /// Reads named mentions from macro token trees.
    pub(crate) mentions: M,
    /// Reads each relation with its configured worker dependencies.
    pub(crate) fills: H,
    /// Assigns grammar roles once the complete tree is available.
    pub(crate) fields: A,
    /// Publish the selected syntax vocabulary.
    pub(crate) vocabulary: Y,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Zero-shadow-tree native syntax fact adapter.
    pub(crate) syntax_tree: T,
    /// Source screening metadata supplied by this parser.
    pub(crate) source_words: SourceWords,
    /// Extract file facts using the linked provider's instruments.
    pub(crate) facts: F,
    /// Encode the extracted facts.
    pub(crate) codec: N,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

impl<S, T, N, I, F, H, M, V, D, L, A, Y, Reset>
    WalkProviderService<WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y>, Reset>
where
    I: Instruments,
    A: FieldsServicePort<Instruments = I>,
{
    /// Write project notes while the file and its source are borrowed.
    fn write_notes(&self, state: &mut RustFile<'_>, out: &mut Bytes)
    where
        V: FileViewServicePort,
        F: FactExtractionServicePort,
        N: NotesOutboundPort,
    {
        let FileParts { tree, .. } = self.ports.files.split(state);
        self.ports
            .codec
            .write(&self.ports.facts.note_of(&tree), out);
    }
}

impl<S, T, N, I, F, H, M, View, D, L, A, Y, Reset, Buffers> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, T, N, I, F, H, M, View, D, L, A, Y>, Reset>
where
    T: Send + Sync + 'static,
    View: FileViewServicePort + Clone + Send + Sync + 'static,
    D: ModelServicePort + Clone + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: MentionServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + RustSyntaxOutboundPort,
    N: NotesOutboundPort + 'static,
    Reset: Fn(I, RustScratch, View, D) -> Buffers + Send + Sync + 'static,
    Buffers: BuffersServicePort,
    I: Instruments,
{
    type Scratch = Buffers;
    fn parser_scratch(&self) -> Self::Scratch {
        (self.reset)(
            self.ports.instruments.clone(),
            RustScratch {
                parser: self.ports.syntax.scratch(),
                ..RustScratch::default()
            },
            self.ports.files.clone(),
            self.ports.model.clone(),
        )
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

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        self.ports.fills.includes_expansions(relation)
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        const DECLARATIONS: [FileRelation; 1] = [MENTION];
        &DECLARATIONS
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        self.ports.language.recognizes(path)
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        SKIPS
    }

    fn source_words(&self) -> SourceWords {
        self.ports.source_words
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        self.ports.syntax.classify_source_words(texts, out);
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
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

impl<S, T, N, I, F, H, M, View, D, L, A, Y, Reset, Buffers, V, Tree> WalkUseCase
    for WalkUseCaseImpl<
        '_,
        Tree,
        WalkProviderService<WalkPorts<S, T, N, I, F, H, M, View, D, L, A, Y>, Reset>,
        V,
    >
where
    Tree: TreeRead,
    T: Send + Sync + 'static,
    View: FileViewServicePort + Clone + Send + Sync + 'static,
    D: ModelServicePort + Clone + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: MentionServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + RustSyntaxOutboundPort,
    N: NotesOutboundPort + 'static,
    Reset: Fn(I, RustScratch, View, D) -> Buffers + Send + Sync + 'static,
    Buffers: BuffersServicePort,
    I: Instruments,
    V: ParsedVisitServicePort<
        WalkProviderService<WalkPorts<S, T, N, I, F, H, M, View, D, L, A, Y>, Reset>,
    >,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = self.scratch.state();

        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkSyntax));
            let syntax_result =
                S::Reader::from((&provider.ports.syntax, tree, &mut scratch.parser)).read(&request);
            provider.ports.instruments.leave(start, &[]);
            syntax_result?;
        }
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkTree));
            if request.fields == FieldRequest::Wanted {
                let classify = provider.ports.fields.classify(&scratch.parser.boundaries);
                let mut fields = tree.take_fields();
                for (index, field) in (0_u32..=u32::MAX).zip(&mut fields.0) {
                    *field = classify(tree.as_ref(), Position::from(index));
                }
                tree.publish_fields(fields);
            }
            provider.ports.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: u64::try_from(usize::from(scratch.parser.written))
                        .unwrap_or(u64::MAX)
                        .into(),
                }],
            );
        }
        let finished_tree = {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkFinished));
            let built = tree.finished().as_ref();
            provider.ports.instruments.leave(start, &[]);
            built
        };
        debug_assert_eq!(
            FileSummary::from(finished_tree).elements,
            scratch.parser.written,
            "the measured Rust element count must include every written node and token"
        );
        let mut file = RustFile {
            elements: finished_tree,
            source: request.source,
            file: request.file,
            symbols: &mut scratch.symbols,
            model: &mut scratch.model,
        };
        self.visit.visit(ParsedFile {
            tree: finished_tree,
            request,
            model: &mut file,
        });
        Ok(())
    }
}

/// Delegate each supported relation over the same canonical file columns.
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
                self.ports.fills.$module(||self.ports.files.fill_relation(file), words, demand, rows)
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
                _words: &mut Dictionary,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

impl<S, T, N, I, F, H, M, V, D, L, A, Y, Reset, Buffers> FillersServicePort
    for WalkProviderService<WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y>, Reset>
where
    T: Send + Sync + 'static,
    V: FileViewServicePort + Clone + Send + Sync + 'static,
    D: ModelServicePort + Clone + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: MentionServicePort + Send + Sync + 'static,
    S: Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    Reset: Fn(I, RustScratch, V, D) -> Buffers + Send + Sync + 'static,
    Buffers: BuffersServicePort,
    I: Instruments,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = RustFile<'f>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(forward);

    absent! {
        analyzed_source: AnalyzedSource => NotYetRead;
        annotation_evaluation: AnnotationEvaluation => NotYetRead;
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
        directive: Directive => NoSuchConstruct;
        document_link: DocumentLink => NotYetRead;
        embedded_expression: EmbeddedExpression => NotYetRead;
        entry: Entry => NotAKeyedDocument;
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
        mapping: Mapping => NotAKeyedDocument;
        module_identity: ModuleIdentity => NotYetRead;
        package_dependency: PackageDependency => NotYetRead;
        pattern_child: PatternChild => NotYetRead;
        pattern_parse: PatternParse => NotYetRead;
        pattern_syntax: PatternSyntax => NotYetRead;
        project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
        prose: Prose => NotADocument;
        qualified_name: QualifiedName => NotYetRead;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
        sequence_element: SequenceElement => NotAKeyedDocument;
        source_dependency: SourceDependency => NotYetRead;
        standard_library_import: StandardLibraryImport => NotYetRead;
        token_link: TokenLink => NotYetRead;
        type_bound: TypeBound => NotYetRead;
        workspace_member: WorkspaceMember => NotYetRead;
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        let whole = if usize::from(FileSummary::from(file.elements).errors) == 0 {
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
        if self.completeness(file).syntax == SyntaxCompleteness::Complete {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Provider(|worker, file, request, out| {
            let mut sinks = out.iter_mut();
            let mut replies = Vec::with_capacity(request.relations.len());
            for relation in request.relations {
                let Some(sink) = sinks.next() else {
                    replies.push(Err(WalkError::Unsupported));
                    continue;
                };
                replies.push(
                    if relation.name == MENTION.name && relation.columns == MENTION.columns {
                        let mut occurrences = sink.take();
                        let mut owners = sink.take();
                        let mut targets = sink.take();
                        let mut files = sink.take();
                        let mut spans = sink.take();
                        for row in worker.ports.mentions.fill(file, request.words) {
                            occurrences.0.push(row.occurrence);
                            owners.0.push(row.owner);
                            targets.0.push(row.target);
                            files.0.push(row.file);
                            spans.0.push(row.span);
                        }
                        sink.column(occurrences);
                        sink.column(owners);
                        sink.column(targets);
                        sink.column(files);
                        sink.column(spans);
                        Ok(FileRows::Complete)
                    } else {
                        Err(WalkError::Unsupported)
                    },
                );
            }
            replies
        })
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|worker, file, out| {
            worker.write_notes(file, out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        match syntax_types::kind_of(kind) {
            Kind::Token(token) => {
                if token == Token::Error {
                    TextCarriage::Omitted
                } else {
                    TextCarriage::Carries
                }
            }
            Kind::Node(_) | Kind::Extra(_) => TextCarriage::Omitted,
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}

impl<S, T, N, I, F, H, M, V, D, L, A, Y, Reset> SyntaxStreamServicePort
    for WalkProviderService<WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y>, Reset>
where
    S: RustSyntaxOutboundPort,
    A: FieldsServicePort,
    Y: SyntaxServicePort,
{
    type Storage = ();
    type Session<'a, Sink: SyntaxVisitServicePort + 'a>
        = SyntaxSessionService<'a, Self, Sink>
    where
        Self: 'a;
    const BINDING_BYTES: &'static [u8] = &[];

    fn expression_prefix<'a>(&self, source: ByteSlice<'a>) -> impl Iterator<Item = u8> + 'a {
        // Parentheses may be transparent. Stop before comments or numeric
        // tokens whose spelling depends on the other side's type.
        <&[u8]>::from(source)
            .iter()
            .copied()
            .take_while(|byte| byte.is_ascii() && !byte.is_ascii_digit() && *byte != b'/')
            .filter(|byte| *byte > 0x20 && !matches!(byte, b'(' | b')'))
    }
    fn fact(
        &self,
        (): &mut Self::Storage,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        self.ports.syntax.fact(file, source, property)
    }
    fn contextual(&self) -> &'static [SyntaxProperty] {
        &[]
    }
    fn grammar(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}

/// A grammar traversal borrows both the worker and its downstream sink.
pub(super) struct SyntaxSessionService<'a, W, V> {
    /// Registered worker.
    worker: &'a W,
    /// Destination of balanced grammar events.
    sink: &'a mut V,
}

impl<'a, W, V> From<(&'a W, &'a mut V, &'a mut ())> for SyntaxSessionService<'a, W, V> {
    fn from((worker, sink, ()): (&'a W, &'a mut V, &'a mut ())) -> Self {
        Self { worker, sink }
    }
}

impl<S, T, N, I, F, H, M, V, D, L, A, Y, Reset, Sink> SyntaxSessionServicePort
    for SyntaxSessionService<
        '_,
        WalkProviderService<WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y>, Reset>,
        Sink,
    >
where
    S: RustSyntaxOutboundPort,
    A: FieldsServicePort,
    Sink: SyntaxVisitServicePort,
{
    fn visit(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let ports = &self.worker.ports;
        S::Native::from((&ports.syntax, &ports.fields, &mut *self.sink))
            .visit(file, source, demand, facts)
    }
}

impl<S, T, N, I, F, H, M, V, D, L, A, Y, Reset> SyntaxTreeProviderServicePort
    for WalkProviderService<WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y>, Reset>
where
    T: SyntaxTreeOutboundPort,
{
    type Storage = T::Storage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TreeSessionService<'a, T, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.ports.syntax_tree.storage()
    }
}

/// Borrowed tree session forwarding directly to `SyntaxTreeOutboundPort`.
pub(super) struct TreeSessionService<'a, T, C>
where
    T: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort + 'a,
{
    /// Underlying native tree session.
    inner: T::Session<'a, C>,
}

impl<'a, S, T, N, I, F, H, M, V, D, L, A, Y, Reset, C>
    From<(
        &'a WalkProviderService<WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y>, Reset>,
        &'a mut C,
        &'a mut T::Storage,
    )> for TreeSessionService<'a, T, C>
where
    T: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort + 'a,
{
    fn from(
        (worker, consumer, storage): (
            &'a WalkProviderService<WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y>, Reset>,
            &'a mut C,
            &'a mut T::Storage,
        ),
    ) -> Self {
        Self {
            inner: T::Session::from((&worker.ports.syntax_tree, consumer, storage)),
        }
    }
}

impl<'a, T, C>
    ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort
    for TreeSessionService<'a, T, C>
where
    T: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort + 'a,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.inner.open_tree(file, source, demand)
    }
}

impl<S: RustSyntaxOutboundPort, T, N, I, F, H, M, V, D, L, A, Y, Reset> PolicyServicePort
    for WalkProviderService<WalkPorts<S, T, N, I, F, H, M, V, D, L, A, Y>, Reset>
{
    type Facts = Vec<Directive>;
    fn prepare(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Self::Facts,
    ) {
        self.ports.syntax.directives(source, annotations, facts);
    }
    fn decide(&self, facts: &Self::Facts, request: SuppressionRequest<'_>) -> Disposition {
        let SuppressionKind::Attributes = request.kind;
        let names = <&str>::from(request.argument);
        let nearest = |warnings| {
            facts
                .iter()
                .rev()
                .filter(|fact| {
                    fact.span.start <= request.span.start
                        && fact.span.end >= request.span.end
                        && if warnings {
                            fact.name.0 == WARNINGS
                        } else {
                            names.split(',').any(|name| name.trim() == fact.name.0)
                        }
                })
                .min_by_key(|fact| u32::from(fact.span.end) - u32::from(fact.span.start))
        };
        match nearest(false).map_or(Level::Warn, |fact| fact.effect) {
            Level::Silent => Disposition::Suppress,

            Level::Warn if nearest(true).is_some_and(|fact| fact.effect == Level::Silent) => {
                Disposition::Suppress
            }
            Level::Warn | Level::Error => Disposition::Publish,
        }
    }
}
