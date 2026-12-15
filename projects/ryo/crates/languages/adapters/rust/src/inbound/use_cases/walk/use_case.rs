//! The provider recognizes Rust files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! The walk classifies requested fields and hydrates elements on the first semantic fill.

use super::readers::fills::interface::FillsServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FileCompleteness, Fill, FillCompleteness, Fillers,
    NoSyntaxRenderer, RelationsItem, Rows, SyntaxCompleteness, TextCarriage, WalkVocabulary,
};

use crate::domain::file_view::types::RustFile;
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS};
use crate::domain::syntax::types::TokenBitWord;

use crate::domain::mention::constants::MENTION;

use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE};
use crate::domain::syntax::types::{Kind, Leaf, ParserScratch, kind_of};
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::RustPoint;
use ryo_language::author::concepts::builders::service::TableBuilderService;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort as _};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkScratch, WalkUseCase};
use ryo_language::{
    Count, CountName, Elements, ExpansionId, ExpansionMarks as _, Expansions, FieldRequest,
    FileColumns, FileRelation, Flag, Instruments, KindBits, MeasurementCount, Offset,
    OptionalCapability, ParseConfigurationIdentity, ParsedFile, ParsedVisitServicePort, PointName,
    Position, ProjectUse, PropertyId, PropertyText, Recognition, Relation, ReportText,
    SkippedDirectory, SourcePath, SourceWords, Symbols, TableBuilder, UnknownName, WalkError,
    WalkRequest,
};
use strum::EnumCount as _;

/// Worker that retains the caller's ports across files.
pub(crate) struct WalkProviderService<P> {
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

/// Open node frame kept while lazily hydrating `Elements` from `FileColumns`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenHydrateFrame {
    /// Exclusive preorder end position of the open node's subtree.
    pub(crate) subtree_end: Position,
    /// Closing byte offset of the open node.
    pub(crate) end: Offset,
}

/// Macro expansion call-site origin attached to every element of an embedded segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExpansionOrigin {
    /// Call-site `MACRO_CALL` host position.
    host: Position,
    /// Monotonic expansion identifier for the host call.
    id: ExpansionId,
}

/// The buffers a worker's walk keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct RustScratch {
    /// The elements of the file in hand, hydrated lazily when a semantic filler or note runs.
    pub(crate) elements: Elements,
    /// The names of the file in hand, hydrated lazily alongside `elements`.
    pub(crate) symbols: Symbols,
    /// What the fillers work out of the file.
    pub(crate) model: ReadIndexes,
    /// Parser-owned buffers and token positions for this file.
    pub(crate) parser: ParserScratch,
    /// Reusable open-node stack used while lazily hydrating `elements` from `FileColumns`.
    pub(crate) hydrate_open: Vec<OpenHydrateFrame>,
}

/// Maximum line-start offset capacity retained in `RustScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 8_192;

/// Maximum scratch text byte capacity retained in `RustScratch` across files (`32 KiB`).
const SOFT_CAP_SCRATCH_TEXT_BYTES: usize = 32 * 1024;

/// Maximum token-bitset word capacity retained in `RustScratch` across files (`1_024` words = `65_536` elements).
const SOFT_CAP_TOKEN_BITS: usize = 1_024;

/// Maximum hydrate stack capacity retained in `RustScratch` across files.
const SOFT_CAP_HYDRATE_OPEN: usize = 1_024;

impl WalkScratch for RustScratch {
    fn reset_after_file(&mut self) {
        // The walk releases service-owned data before returning the buffers.
        if self.model.line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            self.model.line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }
        self.parser.scratch_text.0.clear();
        if self.parser.scratch_text.0.capacity() > SOFT_CAP_SCRATCH_TEXT_BYTES {
            self.parser
                .scratch_text
                .0
                .shrink_to(SOFT_CAP_SCRATCH_TEXT_BYTES);
        }
        self.parser.written = Count::default();
        self.parser.token_bits.clear();
        if self.parser.token_bits.capacity() > SOFT_CAP_TOKEN_BITS {
            self.parser.token_bits.shrink_to(SOFT_CAP_TOKEN_BITS);
        }
        self.hydrate_open.clear();
        if self.hydrate_open.capacity() > SOFT_CAP_HYDRATE_OPEN {
            self.hydrate_open.shrink_to(SOFT_CAP_HYDRATE_OPEN);
        }
    }
}

/// Walked file lent to `Fillers`, pairing the finished `FileColumns` with lazily hydrated `RustFile`
/// buffers and the worker collaborators used during deferred hydration.
#[derive(Debug)]
pub(crate) struct WalkFile<'f, P> {
    /// Worker collaborators available to deferred hydration and relation fills.
    pub(crate) ports: &'f P,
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

impl<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y> WalkPorts<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y>
where
    Q: ryo_language::TreeLookup,
    I: Instruments,
    B: ryo_language::Builders,
    X: ryo_language::ExpansionMarks,
    A: FieldsServicePort<Instruments = I>,
{
    /// Replays one contiguous preorder slice `[start..end)` of `tree` into `table_builder`.
    fn hydrate_segment(
        &self,
        tree: &FileColumns,
        token_bits: &[TokenBitWord],
        open: &mut Vec<OpenHydrateFrame>,
        table_builder: &mut TableBuilder<'_>,
        range: std::ops::Range<Position>,
        expansion: Option<ExpansionOrigin>,
    ) {
        open.clear();
        for raw in u32::from(range.start)..u32::from(range.end) {
            let pos = Position::from(raw);
            while open.last().is_some_and(|frame| frame.subtree_end <= pos) {
                if let Some(frame) = open.pop() {
                    self.builders.leave_node(table_builder, frame.end);
                }
            }
            if let Some(origin) = expansion {
                self.expansion_marks
                    .mark_expansion(table_builder, pos, origin.host, origin.id);
            }
            let element = ryo_language::Element::from((tree, pos));
            let kind = element.kind;
            let span = element.span;
            if self.fields.leaf_at(token_bits, pos) == Leaf::Token {
                match self.lookup.property_of(tree, pos, PropertyId::from(0_u16)) {
                    PropertyText::Recorded(decoded) => {
                        self.builders.decoded_token(
                            table_builder,
                            kind,
                            span.start,
                            span.end,
                            decoded,
                        );
                    }
                    PropertyText::Unrecorded => {
                        self.builders
                            .token(table_builder, kind, span.start, span.end);
                    }
                }
            } else {
                self.builders.enter_node(table_builder, kind, span.start);
                if kind_of(kind) == Kind::Node(Node::Literal) {
                    for prop in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
                        if let PropertyText::Recorded(val) =
                            self.lookup.property_of(tree, pos, prop)
                        {
                            self.builders.node_property(table_builder, prop, val);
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
            self.builders.leave_node(table_builder, frame.end);
        }
    }
}
impl<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y>
    WalkFile<'_, WalkPorts<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y>>
where
    Q: ryo_language::TreeLookup,
    B: ryo_language::Builders,
    X: ryo_language::ExpansionMarks,
    A: FieldsServicePort<Instruments = I>,
    I: Instruments,
{
    /// Lazily hydrates `self.view.elements` and `self.view.symbols` from `self.tree` on the first
    /// semantic fill, named relation fill, or note request for the current file.
    pub(super) fn ensure_elements(&mut self) {
        if self.elements_ready == Flag::Raised {
            return;
        }
        let mut table_builder = TableBuilderService::new(&self.ports.instruments).table_builder(
            self.view.elements,
            self.view.symbols,
            self.view.source,
        );
        for diagnostic in ryo_language::FileDiagnostics::from(self.tree) {
            self.ports.builders.diagnose(
                &mut table_builder,
                ReportText::from(<&str>::from(diagnostic.message)),
                diagnostic.start,
                diagnostic.end,
            );
        }
        let total = Position::from(
            u32::try_from(usize::from(
                ryo_language::FileSummary::from(self.tree).elements,
            ))
            .unwrap_or(u32::MAX),
        );
        let own_end = ryo_language::EmbeddedSpans::from(self.tree)
            .next()
            .map_or(total, |seg| seg.root);
        self.ports.hydrate_segment(
            self.tree,
            self.token_bits,
            self.hydrate_open,
            &mut table_builder,
            Position::from(0_u32)..own_end,
            None,
        );
        let marks =
            ryo_language::author::concepts::expansion_marks::service::ExpansionAdoptionService::new(
                &self.ports.instruments,
            );
        let mut exp_number = 0_u32;
        let mut last_host: Option<Position> = None;
        for seg in ryo_language::EmbeddedSpans::from(self.tree) {
            let exp_id = if last_host == Some(seg.host) {
                ExpansionId::from(exp_number.saturating_sub(1_u32))
            } else {
                let id = ExpansionId::from(exp_number);
                exp_number = exp_number.saturating_add(1_u32);
                last_host = Some(seg.host);
                id
            };
            marks.adopt(&mut table_builder, seg.host);
            self.ports.hydrate_segment(
                self.tree,
                self.token_bits,
                self.hydrate_open,
                &mut table_builder,
                seg.root..seg.end,
                Some(ExpansionOrigin {
                    host: seg.host,
                    id: exp_id,
                }),
            );
            marks.release(&mut table_builder);
        }
        self.elements_ready = Flag::Raised;
    }
}

/// Collaborators lent together when the visitor requests project notes.
#[derive(Debug)]
pub(crate) struct WalkNotes<N, F> {
    /// Extract file facts using the linked provider's instruments.
    pub(crate) facts: F,
    /// Encode the extracted facts.
    pub(crate) codec: N,
}

/// Collaborators injected into the Rust walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y>
where
    I: Instruments,
{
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
    /// Per-file project note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, F>,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

impl<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y>>
where
    Q: ryo_language::TreeLookup,
    B: ryo_language::Builders + Send + Sync + 'static,
    X: ryo_language::ExpansionMarks + Send + Sync + 'static,
    View: crate::domain::file_view::interface::FileViewServicePort + Send + Sync + 'static,
    D: crate::domain::model::interface::ModelServicePort + Send + Sync + 'static,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: crate::domain::fact_extraction::interface::FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: crate::domain::mention::interface::MentionServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
    N: NotesOutboundPort + 'static,
    I: Instruments,
{
    type Scratch = RustScratch;
    type UseCase<'a, Tree: ryo_language::TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, Tree, Self, V>;

    const KIND_COUNT: Count = Count(Node::COUNT + Token::COUNT + Extra::COUNT);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from(NO_CONFIGURATION)
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        match relation {
            Relation::NumericLiteral
            | Relation::Reference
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
            | Relation::PackageDependency
            | Relation::Parameter
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::PatternSyntax
            | Relation::ProjectNamespaceMembership
            | Relation::Prose
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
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

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

/// Walks a file with the provider and the caller's borrowed state.
pub(crate) struct WalkUseCaseImpl<'a, Tree: ryo_language::TreeRead, W: WalkProviderServicePort, V> {
    /// Language services shared across files.
    provider: &'a W,
    /// Destination for the file's syntax tree.
    tree: &'a mut Tree,
    /// Reusable per-file working storage.
    scratch: &'a mut W::Scratch,
    /// Consumer of the completed tree and parsed model.
    visit: &'a mut V,
}

impl<'a, Tree: ryo_language::TreeRead, W: WalkProviderServicePort, V>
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

impl<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y, V, Tree> WalkUseCase
    for WalkUseCaseImpl<
        '_,
        Tree,
        WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y>>,
        V,
    >
where
    Q: ryo_language::TreeLookup,
    Tree: ryo_language::TreeRead,
    B: ryo_language::Builders + Send + Sync + 'static,
    X: ryo_language::ExpansionMarks + Send + Sync + 'static,
    View: crate::domain::file_view::interface::FileViewServicePort + Send + Sync + 'static,
    D: crate::domain::model::interface::ModelServicePort + Send + Sync + 'static,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: crate::domain::fact_extraction::interface::FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: crate::domain::mention::interface::MentionServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    V: ParsedVisitServicePort<
        WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, View, D, L, A, Q, Y>>,
    >,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = &mut *self.scratch;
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
                    for (index, field) in (0_u32..=u32::MAX).zip(&mut fields) {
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
                ryo_language::FileSummary::from(finished_tree).elements,
                scratch.parser.written,
                "the measured Rust element count must include every written node and token"
            );
            let mut file = WalkFile {
                ports: &provider.ports,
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
macro_rules! written {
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
                    file.ensure_elements();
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

impl<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y> Fillers
    for WalkProviderService<WalkPorts<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y>>
where
    Q: ryo_language::TreeLookup,
    B: ryo_language::Builders + Send + Sync + 'static,
    X: ryo_language::ExpansionMarks + Send + Sync + 'static,
    V: crate::domain::file_view::interface::FileViewServicePort + Send + Sync + 'static,
    D: crate::domain::model::interface::ModelServicePort + Send + Sync + 'static,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    A: FieldsServicePort<Instruments = I> + Send + Sync + 'static,
    Y: SyntaxServicePort + Send + Sync + 'static,
    F: crate::domain::fact_extraction::interface::FactExtractionServicePort + Send + Sync + 'static,
    H: FillsServicePort<I>,
    M: crate::domain::mention::interface::MentionServicePort + Send + Sync + 'static,
    S: Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    I: Instruments,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = WalkFile<'f, WalkPorts<S, N, I, F, H, M, B, X, V, D, L, A, Q, Y>>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(written);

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

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        let whole = if usize::from(ryo_language::FileSummary::from(file.tree).errors) == 0 {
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

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        if Self::completeness(file).syntax == SyntaxCompleteness::Complete {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Provider(|worker, file, request, out| {
            let mut sinks = out.iter_mut();
            request
                .relations
                .iter()
                .map(|relation| {
                    let Some(sink) = sinks.next() else {
                        return Err(WalkError::Unsupported);
                    };
                    if relation.name == MENTION.name && relation.columns == MENTION.columns {
                        file.ensure_elements();
                        Ok(worker
                            .ports
                            .mentions
                            .fill(&mut file.view, request.words, *sink))
                    } else {
                        Err(WalkError::Unsupported)
                    }
                })
                .collect()
        })
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|file, out| {
            file.ensure_elements();
            let notes = &file.ports.notes;
            let FileParts { tree, .. } = file.ports.files.split(&mut file.view);
            notes.codec.write(&notes.facts.note_of(&tree), out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        match kind_of(kind) {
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
