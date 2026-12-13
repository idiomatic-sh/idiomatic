//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are Rust, streams the syntax port directly into the `FileTreeWriter`, classifies written field
//! roles when requested, lazily hydrates `Elements` on first semantic fill, and lends the walked
//! file to the caller's `ParsedVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::fields::types::TokenBitWord;
use crate::domain::file_view::types::{RustFile, RustWalk};
use crate::domain::language::constants::{COUNT_ELEMENTS, EMPTY_TEXT, SKIPS};

use crate::domain::mention::constants::MENTION;
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE};

use crate::domain::syntax::types::{Kind, Leaf};
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{SyntaxSource, TapeTexts};
use crate::types::RustPoint;
use ryo_language::author::concepts::builders::service::TableBuilderService;
use ryo_language::walk::interface::{WalkScratch, WalkUseCase};
use ryo_language::{
    Builders as _, BuildersService, Count, CountName, Elements, EmbeddedMapping, EmbeddedText,
    ExpansionId, ExpansionMarks as _, Expansions, FieldRequest, FileRelation, FileTree,
    FileTreeWriter, Flag, Instruments, KindBits, MeasurementCount, NO_FIELD, NameText, Offset,
    OptionalCapability, ParseConfigurationIdentity, ParsedFile, ParsedVisit, PointName, Position,
    ProjectUse, PropertyId, PropertyText, Recognition, Relation, ReportText, SkippedDirectory,
    SourcePath, SourceWords, SymbolTable as _, SymbolTableService, Symbols, TableBuilder,
    TreeRead as _, TreeText as _, TreeWrite as _, UnknownName, WalkError, WalkRequest,
};
use std::fmt::Write as _;
use strum::EnumCount as _;

/// Open node frame kept while lazily hydrating `Elements` from `FileTree`.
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
    /// Reusable scratch buffer for decoded string literals and formatted node properties.
    pub(crate) scratch_text: TapeTexts,
    /// One bit per written tree element: raised when the element was emitted as a token leaf.
    pub(crate) token_bits: Vec<TokenBitWord>,
    /// Reusable open-node stack used while lazily hydrating `elements` from `FileTree`.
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
        BuildersService.clear_elements(&mut self.elements);
        SymbolTableService.clear_symbols(&mut self.symbols);
        ModelService.clear(&mut self.model);
        if self.model.line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            self.model.line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }
        self.scratch_text.0.clear();
        if self.scratch_text.0.capacity() > SOFT_CAP_SCRATCH_TEXT_BYTES {
            self.scratch_text.0.shrink_to(SOFT_CAP_SCRATCH_TEXT_BYTES);
        }
        self.token_bits.clear();
        if self.token_bits.capacity() > SOFT_CAP_TOKEN_BITS {
            self.token_bits.shrink_to(SOFT_CAP_TOKEN_BITS);
        }
        self.hydrate_open.clear();
        if self.hydrate_open.capacity() > SOFT_CAP_HYDRATE_OPEN {
            self.hydrate_open.shrink_to(SOFT_CAP_HYDRATE_OPEN);
        }
    }
}

/// Walked file lent to `Fillers`, pairing the finished `FileTree` with lazily hydrated `RustFile`
/// buffers and the worker collaborators used during deferred hydration.
#[derive(Debug)]
pub(crate) struct WalkFile<'f, P, I, H> {
    /// Worker collaborators available to deferred hydration and relation fills.
    pub(crate) ports: &'f P,
    /// Finished syntax tree written during the walk.
    pub(crate) tree: &'f FileTree<I>,
    /// Bitset marking which positions in `tree` were emitted as tokens.
    pub(crate) token_bits: &'f [TokenBitWord],
    /// Reusable open-node stack for lazy `Elements` hydration.
    pub(crate) hydrate_open: &'f mut Vec<OpenHydrateFrame>,
    /// Whether `view.elements` and `view.symbols` have been hydrated for the current file.
    pub(crate) elements_ready: Flag,
    /// Domain view over the walked file's elements, symbols, and reusable indexes.
    pub(crate) view: RustFile<'f, H>,
}

/// Writes parser steps directly into `FileTreeWriter`, recording a 1-bit token mask per element
/// without building an intermediate syntax tape or eager `Elements` table.
struct DirectSink<'a, 'b, I> {
    /// Target file tree writer.
    writer: &'a mut FileTreeWriter<'b, I>,
    /// Reusable scratch buffer for decoded strings and formatted numeric values.
    scratch_text: &'a mut TapeTexts,
    /// Bitset marking token elements by preorder index.
    token_bits: &'a mut Vec<TokenBitWord>,
    /// Current adopted macro-call host when writing an expansion, or `None` for the file's tree.
    host: Option<Position>,
    /// Current nesting depth inside the active tree or macro argument.
    depth: Count,
    /// Next preorder element position to be written.
    place: Position,
}

impl<I: Instruments> DirectSink<'_, '_, I> {
    /// Opens an element in `FileTreeWriter`, embedding under `self.host` when at top level of an
    /// expansion, and records its token/node bit.
    fn open(&mut self, kind: KindBits, start: Offset, leaf: Leaf) {
        if usize::from(self.depth) == 0_usize
            && let Some(host_pos) = self.host
        {
            let _embedded = self.writer.embed(
                host_pos,
                EmbeddedText {
                    text: NameText::from(EMPTY_TEXT),
                    mapping: EmbeddedMapping::Exact(Offset::from(0_u32)),
                },
            );
        }
        self.writer.enter_node(kind, NO_FIELD, start);
        let idx = usize::try_from(u32::from(self.place)).unwrap_or(usize::MAX);
        let word = idx / 64_usize;
        if word >= self.token_bits.len() {
            self.token_bits
                .resize(word.saturating_add(1_usize), TokenBitWord(0_u64));
        }
        if leaf == Leaf::Token
            && let Some(slot) = self.token_bits.get_mut(word)
        {
            slot.0 |= 1_u64 << (idx % 64_usize);
        }
        self.place = Position::from(u32::from(self.place).saturating_add(1_u32));
    }
}

impl<I: Instruments> Output for DirectSink<'_, '_, I> {
    fn enter(&mut self, kind: KindBits, start: Offset) {
        self.open(kind, start, Leaf::Node);
        self.depth = Count::from(usize::from(self.depth).saturating_add(1_usize));
    }

    fn leave(&mut self, end: Offset) {
        self.depth = Count::from(usize::from(self.depth).saturating_sub(1_usize));
        self.writer.leave_node(end);
    }

    fn token(&mut self, kind: KindBits, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        self.open(kind, start, Leaf::Token);
        if let Some(value) = decoded {
            self.writer.node_property(PropertyId::from(0_u16), value);
        }
        self.writer.leave_node(end);
    }

    fn token_decoded_with(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        write: impl FnOnce(&mut TapeTexts) -> Flag,
    ) {
        self.scratch_text.0.clear();
        let ok = write(self.scratch_text);
        self.open(kind, start, Leaf::Token);
        if ok == Flag::Raised {
            self.writer.node_property(
                PropertyId::from(0_u16),
                NameText::from(self.scratch_text.0.as_str()),
            );
        }
        self.writer.leave_node(end);
    }

    fn property(&mut self, key: PropertyId, value: NameText<'_>) {
        self.writer.node_property(key, value);
    }

    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result {
        self.scratch_text.0.clear();
        self.scratch_text.0.write_fmt(value)?;
        self.writer
            .node_property(key, NameText::from(self.scratch_text.0.as_str()));
        Ok(())
    }

    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset) {
        self.writer
            .diagnose(start, end, NameText::from(<&str>::from(message)));
    }

    fn adopt(&mut self, host: Position) {
        self.host = Some(host);
    }

    fn release(&mut self) {
        self.host = None;
    }
}

impl<S, N, I, F, H, M, B, X, R, V, D, L, A> WalkPorts<S, N, I, F, H, M, B, X, R, V, D, L, A>
where
    I: Instruments,
    V: crate::domain::file_view::interface::ReadFile,
    B: ryo_language::Builders,
    X: ryo_language::ExpansionMarks,
    A: crate::domain::fields::interface::ClassifyFields,
{
    /// Replays one contiguous preorder slice `[start..end)` of `tree` into `table_builder`.
    fn hydrate_segment(
        &self,
        tree: &FileTree<impl Instruments>,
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
            let kind = tree.kind_of(pos);
            let span = tree.span_of(pos);
            if self.fields.leaf_at(token_bits, pos) == Leaf::Token {
                match tree.property_of(pos, PropertyId::from(0_u16)) {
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
                if self.files.syntax().kind_of(kind) == Kind::Node(Node::Literal) {
                    for prop in [NUMERIC_KIND, NUMERIC_VALUE, NUMERIC_SUFFIX] {
                        if let PropertyText::Recorded(val) = tree.property_of(pos, prop) {
                            self.builders.node_property(table_builder, prop, val);
                        }
                    }
                }
                open.push(OpenHydrateFrame {
                    subtree_end: tree.subtree_end_of(pos),
                    end: span.end,
                });
            }
        }
        while let Some(frame) = open.pop() {
            self.builders.leave_node(table_builder, frame.end);
        }
    }
}
impl<S, N, I, F, H, M, B, X, R, V, D, L, A>
    WalkFile<'_, WalkPorts<S, N, I, F, H, M, B, X, R, V, D, L, A>, I, H>
where
    V: crate::domain::file_view::interface::ReadFile,
    B: ryo_language::Builders,
    X: ryo_language::ExpansionMarks,
    A: crate::domain::fields::interface::ClassifyFields,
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
        for diagnostic in self.tree.diagnostics() {
            self.ports.builders.diagnose(
                &mut table_builder,
                ReportText::from(<&str>::from(diagnostic.message)),
                diagnostic.start,
                diagnostic.end,
            );
        }
        let total = Position::from(
            u32::try_from(usize::from(self.tree.element_count())).unwrap_or(u32::MAX),
        );
        let own_end = self
            .tree
            .embedded_segments()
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
        for seg in self.tree.embedded_segments() {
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
pub(crate) struct WalkPorts<S, N, I, F, H, M, B, X, R, V, D, L, A>
where
    I: Instruments,
{
    /// Writes lazy semantic elements.
    pub(crate) builders: B,
    /// Attaches macro origins to replayed elements.
    pub(crate) expansion_marks: X,
    /// Publishes grammar field names in field-code order.
    pub(crate) vocabulary: R,
    /// Splits the file for relation and note readers.
    pub(crate) files: V,
    /// Clears the per-file read indexes.
    pub(crate) model: D,
    /// Reads named mentions from macro token trees.
    pub(crate) mentions: M,
    /// Prepares the structural index on demand.
    pub(crate) shapes: H,
    /// Assigns grammar roles once the complete tree is available.
    pub(crate) fields: A,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Per-file project note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, F>,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

impl<S, N, I, F, H, M, B, X, R, V, D, L, A> WalkUseCase
    for RustWalk<WalkPorts<S, N, I, F, H, M, B, X, R, V, D, L, A>>
where
    B: ryo_language::Builders + Send + Sync + 'static,
    X: ryo_language::ExpansionMarks + Send + Sync + 'static,
    R: crate::domain::labels::interface::Vocabulary + Send + Sync + 'static,
    V: Send + Sync + 'static,
    Self: for<'file> ryo_language::Fillers<
            Instruments = I,
            File<'file> = WalkFile<'file, WalkPorts<S, N, I, F, H, M, B, X, R, V, D, L, A>, I, H>,
        >,
    D: crate::domain::model::interface::Model + Send + Sync + 'static,
    L: crate::domain::language::interface::Language + Send + Sync + 'static,
    A: crate::domain::fields::interface::ClassifyFields + Send + Sync + 'static,
    F: crate::domain::fact_extraction::interface::FactExtraction + Send + Sync + 'static,
    H: crate::domain::rust_shapes::interface::RustShapes + Send + Sync + 'static,
    M: crate::domain::mention::interface::Mention + Send + Sync + 'static,
    S: SyntaxPort + 'static,
    N: NotesPort + 'static,
    I: Instruments,
{
    type Scratch = RustScratch;

    const KIND_COUNT: Count = ryo_language::count_from_le_bytes(
        (Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes(),
    );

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
        self.ports.syntax.source_words()
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }

    fn walk(
        &self,
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_, I>,
        scratch: &mut RustScratch,
        visit: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        let bytes: &[u8] = request.source.into();
        scratch.token_bits.clear();
        let written_elements: Position;
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkSyntax));
            let mut direct_sink = DirectSink {
                writer: tree,
                scratch_text: &mut scratch.scratch_text,
                token_bits: &mut scratch.token_bits,
                host: None,
                depth: Count::from(0_usize),
                place: Position::from(0_u32),
            };
            let syntax_result = self
                .ports
                .syntax
                .read(SyntaxSource(bytes), &mut direct_sink);
            written_elements = direct_sink.place;
            self.ports.instruments.leave(start, &[]);
            syntax_result?;
        }
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkTree));
            if request.fields == FieldRequest::Wanted {
                self.ports.fields.classify(tree, &scratch.token_bits);
            }
            self.ports.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: u64::from(u32::from(written_elements)).into(),
                }],
            );
        }
        let finished_tree = {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkFinished));
            let built = ryo_language::finished(tree);
            self.ports.instruments.leave(start, &[]);
            built
        };
        self.ports.model.clear(&mut scratch.model);
        let mut file = WalkFile {
            ports: &self.ports,
            tree: finished_tree,
            token_bits: &scratch.token_bits,
            hydrate_open: &mut scratch.hydrate_open,
            elements_ready: Flag::Lowered,

            view: RustFile {
                shapes: &self.ports.shapes,
                elements: &mut scratch.elements,
                source: request.source,
                file: request.file,
                symbols: &mut scratch.symbols,
                model: &mut scratch.model,
            },
        };
        visit.visit(ParsedFile {
            tree: finished_tree,
            source: request.source,
            file: request.file,
            path: request.path,
            state: &mut file,
        });
        Ok(())
    }
}
