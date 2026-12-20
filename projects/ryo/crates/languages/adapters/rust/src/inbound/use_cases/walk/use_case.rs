//! The provider recognizes Rust files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! The walk classifies requested fields and hydrates elements on the first semantic fill.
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
use crate::domain::syntax::types::{Kind, Leaf, ParserScratch, TokenBitWord};
use ryo_language::TokenDemand;
use ryo_language::author::concepts::element_reads::types::TableBuilder;
use ryo_language::author::types::{Bytes, SourcePath, SyntaxCompleteness};
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort, NamedFills,
};
use ryo_language::connection::types::{
    Coverage, FieldRequest, FileCompleteness, FileRelation, FileRows, Fill, FillCompleteness,
    ProjectUse, Recognition, WalkRequest,
};
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort as WalkUseCase,
};
use ryo_language::{
    AbsenceCause, Count, CountName, Demand, DiagnosticRows as FileDiagnostics, Dictionary, Element,
    EmbeddedSpans, ExpansionId, Expansions, FileColumns, FileSummary, Flag, Instruments, KindBits,
    MeasurementCount, NameText, OptionalCapability, PointName, Position, PropertyId, PropertyText,
    Relation, RelationsItem, ReportText, RowsServicePort as Rows,
    TableFillServicePort as TableFill, TextCarriage, TreeLookupServicePort as TreeLookup,
    TreeReadServicePort as TreeRead, UnknownName,
};

use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::constants::NUMERIC_KIND;
use crate::domain::syntax::constants::NUMERIC_SUFFIX;
use crate::domain::syntax::constants::NUMERIC_VALUE;
use crate::domain::syntax::types as syntax_types;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort as RustSyntaxOutboundPort;
use crate::types::RustPoint;
use ryo_language::author::concepts::builders::interface::BuildersServicePort as Builders;

use ryo_language::author::concepts::expansion_marks::interface::ExpansionMarksServicePort as ExpansionMarks;

use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::file_view::types::{OpenHydrateFrame, RustScratch};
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
use std::ops::Range;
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
pub(super) struct WalkPorts<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y> {
    /// Read selected parser properties.
    pub(crate) lookup: Q,
    /// Writes lazy semantic elements.
    pub(crate) builders: B,
    /// Attaches macro origins to replayed elements.
    pub(crate) expansion_marks: X,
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
    /// Source screening metadata supplied by this parser.
    pub(crate) source_words: SourceWords,
    /// Extract file facts using the linked provider's instruments.
    pub(crate) facts: F,
    /// Encode the extracted facts.
    pub(crate) codec: N,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

/// Macro expansion call-site origin attached to every element of an embedded segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExpansionOrigin {
    /// Call-site `MACRO_CALL` host position.
    host: Position,
    /// Monotonic expansion identifier for the host call.
    id: ExpansionId,
}

/// Per-file syntax tree and lazily hydrated buffers lent during a file visit.
#[derive(Debug)]
pub(crate) struct WalkFile<'f> {
    /// Finished syntax tree written during the walk.
    pub(crate) tree: &'f FileColumns,
    /// Bitset marking which positions in `tree` were emitted as tokens.
    pub(crate) token_bits: &'f [TokenBitWord],
    /// Reusable open-node stack for lazy `Elements` hydration.
    pub(crate) hydrate_open: &'f mut Vec<OpenHydrateFrame>,
    /// Whether `view.elements` and `view.symbols` have been hydrated for the current file.
    pub(crate) elements_ready: Flag,
    /// Domain view over the walked file's elements, symbols, and reusable indexes.
    pub(crate) view: RustFile<'f>,
}

impl<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y, Reset>
    WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y>, Reset>
where
    Q: TreeLookup,
    I: Instruments,
    B: Builders,
    X: ExpansionMarks,
    A: FieldsServicePort<Instruments = I>,
{
    /// Replays one contiguous preorder slice `[start..end)` of `tree` into `table_builder`.
    fn hydrate_segment(
        &self,
        tree: &FileColumns,
        token_bits: &[TokenBitWord],
        open: &mut Vec<OpenHydrateFrame>,
        table_builder: &mut TableBuilder<'_>,
        range: Range<Position>,
        expansion: Option<ExpansionOrigin>,
    ) {
        open.clear();
        for raw in u32::from(range.start)..u32::from(range.end) {
            let pos = Position::from(raw);
            while open.last().is_some_and(|frame| frame.subtree_end <= pos) {
                if let Some(frame) = open.pop() {
                    self.ports.builders.leave_node(table_builder, frame.end);
                }
            }
            if let Some(origin) = expansion {
                self.ports.expansion_marks.mark_expansion(
                    table_builder,
                    pos,
                    origin.host,
                    origin.id,
                );
            }
            let element = Element::from((tree, pos));
            let kind = element.kind;
            let span = element.span;
            if self.ports.fields.leaf_at(token_bits, pos) == Leaf::Token {
                match self
                    .ports
                    .lookup
                    .property_of(tree, pos, PropertyId::from(0_u16))
                {
                    PropertyText::Recorded(decoded) => {
                        self.ports.builders.decoded_token(
                            table_builder,
                            kind,
                            span.start,
                            span.end,
                            decoded,
                        );
                    }
                    PropertyText::Unrecorded => {
                        self.ports
                            .builders
                            .token(table_builder, kind, span.start, span.end);
                    }
                }
            } else {
                self.ports
                    .builders
                    .enter_node(table_builder, kind, span.start);
                if syntax_types::kind_of(kind) == Kind::Node(Node::Literal) {
                    for prop in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
                        if let PropertyText::Recorded(val) =
                            self.ports.lookup.property_of(tree, pos, prop)
                        {
                            self.ports.builders.node_property(table_builder, prop, val);
                        }
                    }
                }
                open.push(OpenHydrateFrame {
                    subtree_end: element.subtree_end,
                    end: span.end,
                });
            }
        }
        while let Some(frame) = open.pop() {
            self.ports.builders.leave_node(table_builder, frame.end);
        }
    }

    /// Lazily hydrates `state.view.elements` and `state.view.symbols` from `state.tree` on the
    /// first semantic fill, named relation fill, or note request for the current file.
    fn ensure_elements(&self, state: &mut WalkFile<'_>) {
        if state.elements_ready == Flag::Raised {
            return;
        }
        let mut table_builder = self.ports.builders.table_builder(
            state.view.elements,
            state.view.symbols,
            state.view.source,
        );
        for diagnostic in FileDiagnostics::from(state.tree) {
            self.ports.builders.diagnose(
                &mut table_builder,
                ReportText::from(<&str>::from(diagnostic.message)),
                diagnostic.start,
                diagnostic.end,
            );
        }
        let total = Position::from(
            u32::try_from(usize::from(FileSummary::from(state.tree).elements)).unwrap_or(u32::MAX),
        );
        let own_end = EmbeddedSpans::from(state.tree)
            .next()
            .map_or(total, |seg| seg.root);
        self.hydrate_segment(
            state.tree,
            state.token_bits,
            state.hydrate_open,
            &mut table_builder,
            Position::from(0_u32)..own_end,
            None,
        );
        let mut exp_number = 0_u32;
        let mut last_host: Option<Position> = None;
        for seg in EmbeddedSpans::from(state.tree) {
            let exp_id = if last_host == Some(seg.host) {
                ExpansionId::from(exp_number.saturating_sub(1_u32))
            } else {
                let id = ExpansionId::from(exp_number);
                exp_number = exp_number.saturating_add(1_u32);
                last_host = Some(seg.host);
                id
            };
            self.ports
                .expansion_marks
                .adopt(&mut table_builder, seg.host);
            self.hydrate_segment(
                state.tree,
                state.token_bits,
                state.hydrate_open,
                &mut table_builder,
                seg.root..seg.end,
                Some(ExpansionOrigin {
                    host: seg.host,
                    id: exp_id,
                }),
            );
            self.ports.expansion_marks.release(&mut table_builder);
        }
        state.elements_ready = Flag::Raised;
    }

    /// Hydrates elements if needed, extracts the file's project note, and encodes it into `out`.
    fn write_notes(&self, state: &mut WalkFile<'_>, out: &mut Bytes)
    where
        V: FileViewServicePort,
        F: FactExtractionServicePort,
        N: NotesOutboundPort,
    {
        self.ensure_elements(state);
        let FileParts { tree, .. } = self.ports.files.split(&mut state.view);
        self.ports
            .codec
            .write(&self.ports.facts.note_of(&tree), out);
    }
}

impl<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y, Reset, Buffers> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y>, Reset>
where
    Q: TreeLookup,
    B: Builders + Send + Sync + 'static,
    X: ExpansionMarks + Send + Sync + 'static,
    View: FileViewServicePort + Send + Sync + 'static,
    D: ModelServicePort + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: MentionServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + RustSyntaxOutboundPort,
    N: NotesOutboundPort + 'static,
    Reset: Fn(I, RustScratch) -> Buffers + Send + Sync + 'static,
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
        )
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, Tree, Self, V>;

    const KIND_COUNT: Count = Count(Node::COUNT + Token::COUNT + Extra::COUNT);
    // The full Rust view numbers token leaves in preorder alongside syntax nodes.
    const NODE_ID_DEMAND: TokenDemand = TokenDemand::WithTokens;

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

impl<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y, Reset, Buffers, V, Tree> WalkUseCase
    for WalkUseCaseImpl<
        '_,
        Tree,
        WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y>, Reset>,
        V,
    >
where
    Q: TreeLookup,
    Tree: TreeRead,
    B: Builders + Send + Sync + 'static,
    X: ExpansionMarks + Send + Sync + 'static,
    View: FileViewServicePort + Send + Sync + 'static,
    D: ModelServicePort + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: MentionServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + RustSyntaxOutboundPort,
    N: NotesOutboundPort + 'static,
    Reset: Fn(I, RustScratch) -> Buffers + Send + Sync + 'static,
    Buffers: BuffersServicePort,
    I: Instruments,
    V: ParsedVisitServicePort<
        WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y>, Reset>,
    >,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = self.scratch.state();
        let outcome = (|| {
            {
                let start = provider
                    .ports
                    .instruments
                    .enter(PointName::from(RustPoint::WalkSyntax));
                let syntax_result =
                    S::Reader::from((&provider.ports.syntax, tree, &mut scratch.parser))
                        .read(&request);
                provider.ports.instruments.leave(start, &[]);
                syntax_result?;
            }
            {
                let start = provider
                    .ports
                    .instruments
                    .enter(PointName::from(RustPoint::WalkTree));
                if request.fields == FieldRequest::Wanted {
                    let classify = provider.ports.fields.classify(&scratch.parser.token_bits);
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
            let mut file = WalkFile {
                tree: finished_tree,
                token_bits: &scratch.parser.token_bits,
                hydrate_open: &mut scratch.hydrate_open,
                elements_ready: Flag::Lowered,
                view: RustFile {
                    elements: &mut scratch.elements,
                    source: request.source,
                    file: request.file,
                    symbols: &mut scratch.symbols,
                    model: &mut scratch.model,
                },
            };
            self.visit.visit(ParsedFile {
                tree: finished_tree,
                request,
                model: &mut file,
            });
            Ok(())
        })();
        // Reset through the same services that populated this worker. The
        // numbered reader trims retained buffer capacity after every attempt.
        provider
            .ports
            .builders
            .clear_elements(&mut scratch.elements);
        provider.ports.files.clear_symbols(&mut scratch.symbols);
        provider.ports.model.clear(&mut scratch.model);
        outcome
    }
}

/// Delegate each supported relation and defer hydration until the service opens its scope.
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
                self.ports.fills.$module(|| {
                    self.ensure_elements(file);
                    self.ports.files.fill_relation(&mut file.view)
                }, words, demand, rows)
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

impl<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y, Reset, Buffers> FillersServicePort
    for WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y>, Reset>
where
    Q: TreeLookup,
    B: Builders + Send + Sync + 'static,
    X: ExpansionMarks + Send + Sync + 'static,
    V: FileViewServicePort + Send + Sync + 'static,
    D: ModelServicePort + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: MentionServicePort + Send + Sync + 'static,
    S: Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    Reset: Fn(I, RustScratch) -> Buffers + Send + Sync + 'static,
    Buffers: BuffersServicePort,
    I: Instruments,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = WalkFile<'f>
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
        let whole = if usize::from(FileSummary::from(file.tree).errors) == 0 {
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
                        worker.ensure_elements(file);
                        let mut occurrences = sink.take();
                        let mut owners = sink.take();
                        let mut targets = sink.take();
                        let mut files = sink.take();
                        let mut spans = sink.take();
                        for row in worker.ports.mentions.fill(&mut file.view, request.words) {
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
