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
use crate::domain::file_view::types::{
    ParserScratch, PassState, ScriptInput, TypeScriptFile, TypeScriptWalkFile,
};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{
    Dialect, Kind, MaskedScript, PatternNode, ScriptSource, Stretch,
};
use crate::domain::tokens::types::Token;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::embedded::types::Markup;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::types::TypescriptPoint;
use ryo_language::AbsenceCause;
use ryo_language::Count;
use ryo_language::CountName;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Expansions;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::MeasurementCount;
use ryo_language::OptionalCapability;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::UnknownName;
use ryo_language::author::types::ByteSlice;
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
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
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
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as WalkUseCase;
use std::str::Utf8Error;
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
fn markup_of(source: ByteSlice<'_>) -> Result<Markup<'_>, Utf8Error> {
    std::str::from_utf8(<&[u8]>::from(source)).map(Markup)
}

/// Collaborators lent together when the visitor requests project notes.
#[derive(Debug)]
pub(crate) struct WalkNotes<N, F> {
    /// Extract file facts using the linked provider's instruments.
    pub(crate) facts: F,
    /// Encode the extracted facts.
    pub(crate) codec: N,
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
        out: &mut Vec<Stretch>,
    ) -> Recognition {
        out.clear();
        if self.ports.vue.claims(path) == Recognition::Reads {
            if let Ok(markup) = markup_of(source) {
                self.ports.vue.blocks(markup, out);
            }
            return Recognition::Reads;
        }
        if self.ports.svelte.claims(path) == Recognition::Reads {
            if let Ok(markup) = markup_of(source) {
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
                blocks: Vec::new(),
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
            ScriptSource::Embedded(&scratch.blocks)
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
            let mut file = TypeScriptWalkFile {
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
                syntax: &provider.ports.syntax,
                notes: &provider.ports.notes,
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

impl<'v, S, P, N> From<&'v mut TypeScriptWalkFile<'_, S, P, N>> for TypeScriptFile<'v> {
    /// Borrow just the syntax without running any lazy pass.
    fn from(file: &'v mut TypeScriptWalkFile<'_, S, P, N>) -> Self {
        Self {
            table: file.table,
            source: file.source,
            file: file.file,
            model: file.model,
            semantics: None,
            flow: None,
            patterns: None,
            decoded: file.decoded,
        }
    }
}

/// Delegate each whole-relation request to its worker-bound reader.
macro_rules! forward {
    ($( $module:ident: $relation:ident => $with:path; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl RowsServicePort<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                self.ports.fills.$module(file, words, demand, rows)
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

/// Relations TypeScript does not fill in `Fillers`.
macro_rules! each_absent {
    ($callback:path) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            annotation_evaluation: AnnotationEvaluation => NoSuchConstruct;
            attribute_path: AttributePath => NoSuchConstruct;
            binding_event: BindingEvent => NotYetRead;
            binding_resolution: BindingResolution => NotYetRead;
            binding_shadow: BindingShadow => NotYetRead;
            brace_format_field: BraceFormatField => NotYetRead;
            brace_format_parse: BraceFormatParse => NotYetRead;
            bytes_literal: BytesLiteral => NotYetRead;
            constant_key: ConstantKey => NotYetRead;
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
    };
}

/// Shared completeness calculation from a finalized `FileColumns`.
fn completeness_of(table: &FileColumns) -> FileCompleteness {
    let whole = if usize::from(FileSummary::from(table).errors) == 0 {
        SyntaxCompleteness::Complete
    } else {
        SyntaxCompleteness::Incomplete
    };
    FileCompleteness {
        syntax: whole,
        lexical: whole,
    }
}

/// Shared fill-completeness calculation from a finalized `FileColumns`.
fn fills_are_complete_of(table: &FileColumns) -> FillCompleteness {
    if usize::from(FileSummary::from(table).errors) == 0 {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Shared token spelling carriage rule.
fn spells_of(kind: KindBits) -> TextCarriage {
    match syntax_types::kind_of(kind) {
        Kind::Token(_) | Kind::Extra(_) => TextCarriage::Carries,
        Kind::Node(_) | Kind::Pattern(_) => TextCarriage::Omitted,
    }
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
        = TypeScriptWalkFile<'f, S, S::Projection, WalkNotes<N, F>>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(forward);

    each_absent!(absent);

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.table)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.ports.fills.coverage(relation)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.table)
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|_, file, out| {
            let notes = file.notes;
            let note = notes.facts.noted(&TypeScriptFile::from(file));
            notes.codec.write(&note, out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}
