//! The provider recognizes Python files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.

use super::constants::PYTHON_SOURCE_WORD_COLUMNS;
use super::readers::fills::interface::FillsServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::indent_region::interface::IndentRegionServicePort;
use crate::domain::labels::interface::{Labels as _, OrderedFieldNames as _};
use crate::domain::labels::service::LabelsService;
use crate::domain::lexical_facts::constants::{BUILTIN_ATTRIBUTES, MODULE_GLOBALS};
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::interface::ParsedModuleServicePort;
use crate::domain::model_view::interface::{BuildModel, SemanticsAccess};
use crate::domain::model_view::types::{
    Analysed, Built, FillBuffers, ModelPart, ModelRead, SemanticModel,
};
use crate::domain::model_view::types::{ParsedModule, PythonScratch};
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::nodes::types::Node;
use crate::domain::qualification::constants::{
    AMBIGUOUS, BUILTIN, BUILTIN_NAMES, LOCAL, UNRESOLVED,
};
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::domain::relations::types::{PythonFile, PythonWalkFile};
use crate::domain::rendering::interface::Rendering as _;
use crate::domain::standard_library::interface::StandardLibrary as _;
use crate::domain::standard_library::service::StandardLibraryService;
use crate::domain::standard_library::types::{
    ModulePath, StandardLibraryMembership, TargetVersion,
};
use crate::domain::syntax::service::{kind_names, kind_of};
use crate::domain::syntax::types::Kind;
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
use crate::settings::Settings;
use crate::types::{IndexedFile, PythonPoint, PythonSemantics, PythonWalk, SemanticProvider};
use ryo_language::walk::interface::SyntaxReadServicePort as _;

use ryo_language::walk::interface::{WalkProviderServicePort, WalkScratch, WalkUseCase};
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FileCompleteness, Fill, FillCompleteness,
    FillExtent, Fillers, KindBits, RelationsItem, RenderOutcome, RenderRequest, Rows,
    SyntaxCompleteness, TextCarriage, WalkVocabulary,
};
use ryo_language::{
    Count, CountName, Expansions, FieldRequest, FileRelation, FileTreeWriter, FixedNames,
    IdentifierTest, Instruments, MeasurementCount, NameText, OptionalCapability,
    ParseConfigurationIdentity, ParsedFile, ParsedVisitServicePort, PointName, ProjectUse,
    Recognition, Relation, SkippedDirectory, SourcePath, SourceWords, TreeRead as _, UnknownName,
    WalkError, WalkRequest, WordForm, count_from_le_bytes,
};
use std::collections::HashSet;
use strum::EnumCount as _;

/// Whether `text` is a valid Python identifier (`XID_Start` or `_`, then `XID_Continue`).
pub(crate) fn is_identifier(text: NameText<'_>) -> ryo_language::Flag {
    let mut chars = <&str>::from(text).chars();
    let valid = chars
        .next()
        .is_some_and(|ch| ch == '_' || unicode_ident::is_xid_start(ch))
        && chars.all(unicode_ident::is_xid_continue);
    if valid {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// Unit identifier classifier exposed through `WalkProviderServicePort::source_words`.
struct PythonIdentifierTest;

impl IdentifierTest for PythonIdentifierTest {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if is_identifier(*text) == ryo_language::Flag::Raised {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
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
pub(crate) struct WalkProviderService<P> {
    /// The selected worker ports.
    pub(crate) ports: P,
}

impl<P> WalkProviderService<P> {
    /// Bind the selected ports once for the lifetime of the worker.
    pub(crate) const fn new(ports: P) -> Self {
        Self { ports }
    }
}

/// The ports the walk calls, which the edge injects.
pub(crate) struct WalkPorts<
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
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
> {
    /// Worker projection for formats.
    pub(crate) formats: D,
    /// Worker projection for raw fields.
    pub(crate) raw_fields: P,
    /// Worker projection for literal parses.
    pub(crate) literal_parses: T,
    /// Interpolation rows for the standard format grammar.
    pub(crate) spelling: Voc,
    /// Worker interpolation projection.
    pub(crate) fstrings: <PythonSemantics as SemanticProvider<I>>::FStrings<Voc>,
    /// Readers shared by direct and lazy file views.
    pub(crate) direct: PythonWalk<I, R, U, Voc>,
    /// Lazy semantic stages selected by the provider.
    pub(crate) builder: <PythonSemantics as SemanticProvider<I>>::Builder,
    /// Renderer for individual syntax requests.
    pub(crate) renderer: crate::domain::rendering::service::RenderingService<I, Voc>,
    /// Whole-file expression types.
    pub(crate) types: crate::domain::type_facts::service::TypeFactsService<
        I,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: A,
    /// The settings the files are read under.
    pub(crate) settings: Settings,
    /// The parser adapter.
    pub(crate) syntax: S,
    /// The per-file note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, E>,
    /// The measuring kit.
    pub(crate) instruments: I,
    /// The brace-format parser adapter.
    pub(crate) brace_format: B,
    /// The percent-format parser adapter.
    pub(crate) format_syntax: F,
    /// The string-annotation literal expression parser adapter.
    pub(crate) literal_expression: L,
}

/// The buffers a worker's walk keeps from file to file: the file view's, and what it decides the type expressions through.
#[derive(Debug)]
pub(crate) struct PythonWalkScratch {
    /// Syntax buffers and the model shared with annotation resolution.
    pub(crate) file: PythonScratch,
    /// Fill-only buffers never lent to the parser.
    pub(crate) buffers: FillBuffers,
}

impl Default for PythonWalkScratch {
    /// A worker's buffers, born with the fixed names the language states for the run: its fillers write each by its handle,
    /// the same word in every file, so no word is forgotten when a file begins.
    fn default() -> Self {
        let mut file = PythonScratch::default();
        file.model.words.get_mut().fixed.declared = fixed_names().0;
        Self {
            file,
            buffers: FillBuffers::default(),
        }
    }
}

/// Maximum per-element vector capacity retained in `PythonWalkScratch` across files.
const SOFT_CAP_ELEMENTS: usize = 16_384;

/// Maximum auxiliary vector capacity retained in `PythonWalkScratch` across files.
const SOFT_CAP_AUX: usize = 2_048;

/// Maximum string/path scratch capacity retained in `PythonWalkScratch` across files (`16 KiB`).
const SOFT_CAP_TEXT_BYTES: usize = 16 * 1024;

/// Maximum interned name text byte capacity retained in `SemanticModel` across files (`64 KiB`).
const SOFT_CAP_MODEL_TEXT_BYTES: usize = 64 * 1024;

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl WalkScratch for PythonWalkScratch {
    fn reset_after_file(&mut self) {
        let elem_cap = Count::from(SOFT_CAP_ELEMENTS);
        let aux_cap = Count::from(SOFT_CAP_AUX);
        clear_and_shrink_vec(&mut self.file.walk.parents, elem_cap);
        clear_and_shrink_vec(&mut self.file.walk.ends, elem_cap);
        clear_and_shrink_vec(&mut self.file.walk.strings, aux_cap);
        clear_and_shrink_vec(&mut self.file.walk.imports, aux_cap);
        clear_and_shrink_vec(&mut self.file.walk.segments, aux_cap);
        clear_and_shrink_vec(&mut self.file.walk.open_ends, aux_cap);
        clear_and_shrink_vec(&mut self.file.walk.hosts, aux_cap);
        clear_and_shrink_vec(&mut self.file.forms.typing, aux_cap);
        clear_and_shrink_vec(&mut self.file.forms.generic, aux_cap);
        self.file.path.0.clear();
        if self.file.path.0.capacity() > SOFT_CAP_TEXT_BYTES {
            self.file.path.0.shrink_to(SOFT_CAP_TEXT_BYTES);
        }

        let buffers = &mut self.buffers;
        buffers.text.0.clear();
        if buffers.text.0.capacity() > SOFT_CAP_TEXT_BYTES {
            buffers.text.0.shrink_to(SOFT_CAP_TEXT_BYTES);
        }
        clear_and_shrink_vec(&mut buffers.brackets, aux_cap);
        clear_and_shrink_vec(&mut buffers.links.next, elem_cap);
        clear_and_shrink_vec(&mut buffers.links.previous, elem_cap);
        clear_and_shrink_vec(&mut buffers.links.pair, elem_cap);
        clear_and_shrink_vec(&mut buffers.links.around, elem_cap);
        clear_and_shrink_vec(&mut buffers.regions, aux_cap);
        clear_and_shrink_vec(&mut buffers.lines.0, elem_cap);
        clear_and_shrink_vec(&mut buffers.types, elem_cap);
        ModelService.clear_key_table(&mut buffers.keys);
        clear_and_shrink_vec(&mut buffers.keys.classes, elem_cap);
        clear_and_shrink_vec(&mut buffers.keys.pending, aux_cap);
        ModelService.clear_key_table(&mut buffers.shapes);
        clear_and_shrink_vec(&mut buffers.shapes.classes, elem_cap);
        clear_and_shrink_vec(&mut buffers.shapes.pending, aux_cap);
        clear_and_shrink_vec(&mut buffers.owned, aux_cap);
        clear_and_shrink_vec(&mut buffers.annotations.class, elem_cap);
        clear_and_shrink_vec(&mut buffers.annotations.bodies, aux_cap);
        clear_and_shrink_vec(&mut buffers.annotations.excluded, elem_cap);
        clear_and_shrink_vec(&mut buffers.annotations.nearest, elem_cap);
        clear_and_shrink_vec(&mut buffers.annotations.done, elem_cap);
        clear_and_shrink_vec(&mut buffers.annotations.chain, aux_cap);
        clear_and_shrink_vec(&mut buffers.annotations.clauses, aux_cap);
        clear_and_shrink_vec(&mut buffers.positions, aux_cap);
        clear_and_shrink_vec(&mut buffers.open_regions, aux_cap);
        clear_and_shrink_vec(&mut buffers.format_parses, aux_cap);

        let model = &mut self.file.model;
        let model_oversized = model.names.entries.capacity() > SOFT_CAP_ELEMENTS
            || model.names.texts.0.capacity() > SOFT_CAP_MODEL_TEXT_BYTES
            || model.names.slots.capacity() > SOFT_CAP_ELEMENTS
            || model.lexical.scope_of.capacity() > SOFT_CAP_ELEMENTS
            || model.schedule.steps.capacity() > SOFT_CAP_ELEMENTS
            || model.flow.events.capacity() > SOFT_CAP_ELEMENTS
            || model.words.get_mut().names.0.capacity() > SOFT_CAP_ELEMENTS
            || model.qualified_path.get_mut().0.capacity() > SOFT_CAP_TEXT_BYTES;
        if model_oversized {
            let declared = std::mem::take(&mut model.words.get_mut().fixed.declared);
            *model = SemanticModel::default();
            model.words.get_mut().fixed.declared = declared;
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
    D: FormatSyntaxServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    P: RawFormatServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, Voc>>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: ParsedModuleServicePort<I>,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
{
    type Scratch = PythonWalkScratch;
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, 'tree, Self, V>;

    const KIND_COUNT: Count =
        count_from_le_bytes((Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes());

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[OptionalCapability::ModuleIdentity]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        self.ports.settings.into()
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
            identifier: |texts, out| PythonIdentifierTest.classify(texts, out),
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
    D: FormatSyntaxServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    P: RawFormatServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    V,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
> WalkUseCase
    for WalkUseCaseImpl<
        '_,
        '_,
        WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, Voc>>,
        V,
    >
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: ParsedModuleServicePort<I>,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
    V: ParsedVisitServicePort<
        WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, Voc>>,
    >,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = &mut *self.scratch;
        let mut elements_written = 0_u64;
        let syntax_mark = provider
            .ports
            .instruments
            .enter(PointName::from(PythonPoint::WalkSyntax));
        scratch.file.model.target = TargetVersion::from(provider.ports.settings.target_version());
        let result = (|| {
            let mut reader = S::Reader::from((&provider.ports.syntax, tree, &mut scratch.file));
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
            } = S::parsed(&mut reader)?;
            elements_written =
                u64::try_from(usize::from(finalized.element_count())).unwrap_or(u64::MAX);
            let target = model.target;
            let text = match walked_ast.recovered.as_deref() {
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
                typed: std::cell::OnceCell::new(),
                builder: &provider.ports.builder,
                renderer: &provider.ports.renderer,
                types: &provider.ports.types,
                indentation: &provider.ports.direct.indentation,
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
        provider.ports.instruments.leave(
            syntax_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_ELEMENTS),
                value: elements_written.into(),
            }],
        );
        result
    }
}

/// Where a name comes from, as the fillers write it: the same in every file.
const PROVENANCE: &[&str] = &[BUILTIN, LOCAL, UNRESOLVED, AMBIGUOUS];

/// The texts Python's fillers write that are the same in every file: the fixed names of the run.
pub(crate) fn fixed_names() -> FixedNames {
    let concepts: [&[&'static str]; 18] = [
        crate::domain::token_links::constants::FIXED_NAMES,
        crate::domain::relations::collections::relations::expression_type::constants::FIXED_NAMES,
        crate::domain::expression_types::constants::FIXED_NAMES,
        crate::domain::literal_facts::constants::FIXED_NAMES,
        crate::domain::semantic_syntax::constants::FIXED_NAMES,
        crate::domain::relations::collections::relations::compiler_feature::constants::FIXED_NAMES,
        crate::domain::annotation_evaluation::constants::FIXED_NAMES,
        crate::domain::spec_facts::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::format_specification::constants::FIXED_NAMES,
        crate::domain::format_syntax::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::literal_expression::constants::FIXED_NAMES,
        crate::domain::literal_expression_parsing::constants::FIXED_NAMES,
        &crate::domain::format_syntax::constants::FLAG_SPELLINGS,
        crate::domain::name_facts::constants::FIXED_NAMES,
        crate::domain::terminal_flow::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::brace_format::constants::FIXED_NAMES,
        crate::domain::binding_facts::constants::FIXED_NAMES,
        PROVENANCE,
    ];
    let implicit = crate::domain::lexical_facts::constants::FIXED_NAMES;
    let catalogs = BUILTIN_ATTRIBUTES
        .iter()
        .chain(MODULE_GLOBALS)
        .map(|entry| entry.name);
    let mut stated = HashSet::new();
    FixedNames(
        concepts
            .into_iter()
            .chain([implicit])
            .flatten()
            .map(|&text| NameText::from(text))
            .chain(BUILTIN_NAMES.iter().copied())
            .chain(catalogs)
            .filter(|name| {
                let text = <&str>::from(*name);
                !text.is_empty() && stated.insert(text)
            })
            .collect(),
    )
}

impl<I: Instruments, M: BuildModel<Instruments = I>, G> SemanticsAccess
    for PythonFile<'_, I, M, G>
{
    type Builder = M;
    fn semantics(&mut self, part: ModelPart) -> ModelRead<'_, I> {
        let tree = self.syntax.tree;
        Self::Builder::built(self.builder, self.model, &mut self.built, part, tree);
        ModelRead {
            model: self.model,
            table: self.syntax.table,
            tree,
            file: self.syntax.file,
            syntax: self.syntax.completeness.syntax,
        }
    }
}

/// Reborrow the walk's model and buffers while a reader uses its indexed file.
pub(crate) struct IndexedGuard<'a, I: Instruments> {
    /// Indexed projection for the current request.
    file: IndexedFile<'a, I>,
    /// Model stages shared with subsequent reads.
    built: &'a mut Built,
    /// Analyses shared with subsequent keyed reads.
    analysed: &'a mut Analysed,
}

impl<'a, I: Instruments> std::ops::Deref for IndexedGuard<'a, I> {
    type Target = IndexedFile<'a, I>;

    fn deref(&self) -> &Self::Target {
        &self.file
    }
}

impl<I: Instruments> std::ops::DerefMut for IndexedGuard<'_, I> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.file
    }
}

impl<I: Instruments> Drop for IndexedGuard<'_, I> {
    fn drop(&mut self) {
        // An interrupted reader may have marked unfinished stages as ready.
        if !std::thread::panicking() {
            *self.built = self.file.built;
            *self.analysed = self.file.analysed;
        }
    }
}

impl<'a, N, B, F, L, I, U, Voc: crate::domain::model_names::interface::NameBatchServicePort>
    From<
        &'a mut PythonWalkFile<
            '_,
            N,
            B,
            F,
            L,
            I,
            <PythonSemantics as SemanticProvider<I>>::Builder,
            <PythonSemantics as SemanticProvider<I>>::Nodes,
            U,
            Voc,
        >,
    > for IndexedGuard<'a, I>
where
    I: Instruments,
{
    fn from(
        source: &'a mut PythonWalkFile<
            '_,
            N,
            B,
            F,
            L,
            I,
            <PythonSemantics as SemanticProvider<I>>::Builder,
            <PythonSemantics as SemanticProvider<I>>::Nodes,
            U,
            Voc,
        >,
    ) -> Self {
        let index = source
            .typed
            .get_or_init(|| source.nodes.index_ast(source.ast));
        let own = source
            .ast
            .segments
            .first()
            .map_or(index.nodes.len(), |segment| {
                usize::try_from(u32::from(segment.first)).unwrap_or(usize::MAX)
            });
        let file = PythonFile {
            builder: source.builder,
            types: source.types,
            syntax: SyntaxFile {
                table: source.table,
                nodes: index.nodes.get(..own).unwrap_or_default(),
                tree: TypedTree {
                    segments: &source.ast.segments,
                    parents: &source.ast.parents,
                    ends: &source.ast.ends,
                    nodes: &index.nodes,
                    annotations: source.ast.annotations,
                    declarations: source.ast.declarations,
                },
                text: source.text,
                file: source.file_id,
                completeness: source.ast.completeness,
            },
            target: source.target,
            model: source.model,
            built: source.built,
            analysed: source.analysed,
            buffers: source.buffers,
        };
        Self {
            file,
            built: &mut source.built,
            analysed: &mut source.analysed,
        }
    }
}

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

/// Generates absent filler methods returning `Fill::Absent`.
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

/// Relations Python does not fill in `Fillers` (manifest/filesystem are answered elsewhere).
macro_rules! each_absent {
    ($callback:path) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            attribute_path: AttributePath => NoSuchConstruct;
            directive: Directive => NoSuchConstruct;
            document_link: DocumentLink => NoSuchConstruct;
            entry: Entry => NotAKeyedDocument;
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
            impl_block: ImplBlock => NoSuchConstruct;
            manifest_diagnostic: ManifestDiagnostic => NotYetRead;
            mapping: Mapping => NotAKeyedDocument;
            module_identity: ModuleIdentity => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            pattern_child: PatternChild => NotYetRead;
            pattern_parse: PatternParse => NotYetRead;
            pattern_syntax: PatternSyntax => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            sequence_element: SequenceElement => NotAKeyedDocument;
            source_dependency: SourceDependency => NotYetRead;
            type_bound: TypeBound => NoSuchConstruct;
            visibility: Visibility => NoSuchConstruct;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}

/// Shared completeness body.
fn completeness_of(completeness: Wholeness) -> FileCompleteness {
    FileCompleteness {
        syntax: completeness.syntax,
        lexical: completeness.lexical,
    }
}

/// Shared fill-completeness body without eagerly building deferred semantic parts.
///
/// Strictly flow-independent: checks only syntax completeness and standard-library target verification.
/// Per-relation flow partiality (`FlowState::Incomplete`) is reported lazily via `rows.partial(...)`
/// when a flow-dependent relation is actually filled.
pub(super) fn fills_are_complete_of(
    completeness: Wholeness,
    target: TargetVersion,
) -> FillCompleteness {
    let complete = completeness.syntax == SyntaxCompleteness::Complete
        && StandardLibraryService.contains(
            target,
            ModulePath(crate::domain::language::constants::STDLIB_PROBE_MODULE),
        ) != StandardLibraryMembership::UnverifiedRelease;
    if complete {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Shared token spelling carriage rule.
fn spells_of(kind: KindBits) -> TextCarriage {
    match kind_of(kind) {
        Kind::Token(_) | Kind::Extra(Extra::Whitespace) => TextCarriage::Carries,
        Kind::Node(_)
        | Kind::Extra(
            Extra::Identifier
            | Extra::Decorator
            | Extra::ElifElseClause
            | Extra::CallArguments
            | Extra::ParameterWithDefault
            | Extra::TypeParams
            | Extra::PatternArguments
            | Extra::PatternKeyword
            | Extra::StringPart
            | Extra::BytesPart
            | Extra::FStringPart
            | Extra::TStringPart
            | Extra::IpyEscapeCommand,
        ) => TextCarriage::Omitted,
    }
}

/// Shared vocabulary declaration.
fn vocabulary_of(
    kinds: ryo_language::WalkKinds,
    fields: ryo_language::FieldNames,
) -> WalkVocabulary {
    WalkVocabulary {
        kinds,
        fields,
        fixed: fixed_names(),
    }
}

/// Indexed data and the worker's named reader for static file callbacks.
pub(crate) struct DirectFile<'f, I: Instruments, U, Voc> {
    /// Renderer selected by the worker.
    pub(crate) renderer: &'f crate::domain::rendering::service::RenderingService<I, Voc>,
    /// Materialized file used by ordinary relation readers.
    pub(crate) indexed: IndexedFile<'f, I>,
    /// Worker reader for the named indentation relation.
    pub(crate) indentation: &'f U,
}

impl<'a, 'f, I: Instruments, U, Voc: crate::domain::model_names::interface::NameBatchServicePort>
    From<&'a mut DirectFile<'f, I, U, Voc>> for &'a mut IndexedFile<'f, I>
{
    fn from(file: &'a mut DirectFile<'f, I, U, Voc>) -> Self {
        &mut file.indexed
    }
}

impl<
    I: Instruments,
    R: FillsServicePort<I>,
    U: IndentRegionServicePort + Send + Sync + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
> PythonWalk<I, R, U, Voc>
{
    /// Direct readers also serve already indexed views.
    const fn direct(&self) -> &Self {
        self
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
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
> WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, Voc>>
{
    /// Readers shared by lazy and direct views.
    const fn direct(&self) -> &PythonWalk<I, R, U, Voc> {
        &self.ports.direct
    }
}

impl<
    I: Instruments,
    R: FillsServicePort<I>,
    U: IndentRegionServicePort + Send + Sync + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
> ryo_language::SyntaxRenderer<PythonWalk<I, R, U, Voc>> for PythonWalk<I, R, U, Voc>
{
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        file: &mut DirectFile<'_, I, U, Voc>,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(file
            .renderer
            .render_file(&file.indexed.syntax, &request, words))
    }
}

impl<
    I: Instruments,
    R: FillsServicePort<I>,
    U: IndentRegionServicePort + Send + Sync + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
> Fillers for PythonWalk<I, R, U, Voc>
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }
    type File<'f>
        = DirectFile<'f, I, U, Voc>
    where
        Self: 'f;

    type Renderer = Self;

    each_reader!(forward, &mut IndexedFile<'_, I>);
    each_absent!(absent);

    absent! {
        brace_format_field: BraceFormatField => NotYetRead;
        brace_format_parse: BraceFormatParse => NotYetRead;
        format_field: FormatField => NotYetRead;
        format_parse: FormatParse => NotYetRead;
        format_specification: FormatSpecification => NotYetRead;
        literal_expression_parse: LiteralExpressionParse => NotYetRead;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.indexed.syntax.completeness)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if matches!(
            relation,
            Relation::BraceFormatField
                | Relation::BraceFormatParse
                | Relation::FormatField
                | Relation::FormatParse
                | Relation::FormatSpecification
                | Relation::LiteralExpressionParse
                | Relation::RawFormatField
                | Relation::RawFormatSegment
        ) {
            Coverage::Absent(AbsenceCause::NotYetRead)
        } else {
            self.fills.coverage(relation)
        }
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.indexed.syntax.completeness, file.indexed.target)
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Provider(|file, request, out| {
            let mut results = Vec::with_capacity(request.relations.len());
            for (idx, relation) in request.relations.iter().enumerate() {
                if **relation == INDENT_REGION {
                    if let Some(sink) = out.get_mut(idx) {
                        results.push(Ok(file.indentation.fill(
                            &file.indexed.syntax,
                            &mut file.indexed.buffers.regions,
                            &mut file.indexed.buffers.open_regions,
                            request.words,
                            *sink,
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

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        vocabulary_of(
            kind_names(&self.instruments),
            LabelsService.vocabulary(&self.instruments).names(),
        )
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
    D: FormatSyntaxServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    P: RawFormatServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
>
    ryo_language::SyntaxRenderer<
        WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, Voc>>,
    > for WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, Voc>>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: ParsedModuleServicePort<I>,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
{
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        file: &mut PythonWalkFile<
            '_,
            WalkNotes<N, E>,
            B,
            F,
            L,
            I,
            <PythonSemantics as SemanticProvider<I>>::Builder,
            <PythonSemantics as SemanticProvider<I>>::Nodes,
            U,
            Voc,
        >,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        let renderer = file.renderer;
        let target = IndexedGuard::from(file);
        Ok(renderer.render_file(&target.syntax, &request, words))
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
    D: FormatSyntaxServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    P: RawFormatServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    T: LiteralExpressionParsingServicePort<Nodes = <PythonSemantics as SemanticProvider<I>>::Nodes>
        + Send
        + Sync
        + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
> Fillers for WalkProviderService<WalkPorts<S, N, I, B, F, L, A, E, R, D, P, T, U, Voc>>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: ParsedModuleServicePort<I>,
    N: NotesOutboundPort + 'static,
    I: Instruments,
    B: BraceFormatOutboundPort,
    F: FormatSyntaxOutboundPort,
    L: LiteralExpressionOutboundPort,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = PythonWalkFile<
        'f,
        WalkNotes<N, E>,
        B,
        F,
        L,
        I,
        <PythonSemantics as SemanticProvider<I>>::Builder,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
        U,
        Voc,
    >
    where
        Self: 'f;

    type Renderer = Self;

    each_reader!(forward, IndexedGuard<'_, I>);
    each_absent!(absent);

    fn brace_format_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        BraceFormatReader {
            spelling: &self.ports.spelling,
            port,
            nodes: &self.direct().nodes,
        }
        .fill_parse(&mut IndexedGuard::from(file), words, rows);
        Fill::Written(FillExtent::Whole)
    }

    fn brace_format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        BraceFormatReader {
            spelling: &self.ports.spelling,
            port,
            nodes: &self.direct().nodes,
        }
        .fill_field(&mut IndexedGuard::from(file), words, rows);
        Fill::Written(FillExtent::Whole)
    }

    fn format_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let reader = FormatReader::new(
            file.format_syntax,
            &self.ports.formats,
            &self.direct().nodes,
        );
        reader.fill_parse(&mut IndexedGuard::from(file), words, rows);
        Fill::Written(FillExtent::Whole)
    }

    fn format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatField as RelationsItem>::Row>,
    ) -> Fill {
        let reader = FormatReader::new(
            file.format_syntax,
            &self.ports.formats,
            &self.direct().nodes,
        );
        reader.fill_field(&mut IndexedGuard::from(file), words, rows);
        Fill::Written(FillExtent::Whole)
    }

    fn format_specification(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatSpecification as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        FormatSpecificationReader {
            spelling: &self.ports.spelling,
            nodes: &self.direct().nodes,
            port,
            writer: &self.ports.fstrings,
        }
        .fill_spec(&mut IndexedGuard::from(file), words, rows);
        Fill::Written(FillExtent::Whole)
    }

    fn literal_expression_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::LiteralExpressionParse as RelationsItem>::Row>,
    ) -> Fill {
        let reader = LiteralExpressionReader::new(
            file.literal_expression,
            &self.ports.literal_parses,
            &self.direct().nodes,
            &self.direct().literals,
        );
        reader.fill_parse(&mut IndexedGuard::from(file), words, rows);
        Fill::Written(FillExtent::Whole)
    }

    fn raw_format_segment(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatSegment as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.format_syntax;
        RawFormatReader {
            spelling: &self.ports.spelling,
            writer: &self.ports.raw_fields,
            port,
            nodes: &self.direct().nodes,
            literals: &self.direct().literals,
        }
        .fill_segment(&mut IndexedGuard::from(file), words, demand, rows)
    }

    fn raw_format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.format_syntax;
        RawFormatReader {
            spelling: &self.ports.spelling,
            nodes: &self.direct().nodes,
            literals: &self.direct().literals,
            port,
            writer: &self.ports.raw_fields,
        }
        .fill_field(&mut IndexedGuard::from(file), words, rows);
        Fill::Written(FillExtent::Whole)
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.ast.completeness)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.direct().fills.coverage(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.ast.completeness, file.target)
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Provider(|file, request, out| {
            if !request.relations.iter().any(|rel| **rel == INDENT_REGION) {
                return request
                    .relations
                    .iter()
                    .map(|_| Err(WalkError::Unsupported))
                    .collect();
            }
            let indentation = file.indentation;
            let target = &mut *IndexedGuard::from(file);
            let mut results = Vec::with_capacity(request.relations.len());
            for (idx, relation) in request.relations.iter().enumerate() {
                if **relation == INDENT_REGION {
                    if let Some(sink) = out.get_mut(idx) {
                        results.push(Ok(indentation.fill(
                            &target.syntax,
                            &mut target.buffers.regions,
                            &mut target.buffers.open_regions,
                            request.words,
                            *sink,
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

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromSource(|file, tree, bytes, out| {
            let notes = file.notes;
            let target = IndexedGuard::from(file);
            let note = notes.facts.noted_walk(&target.syntax, tree, bytes);
            notes.codec.write(&note, out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        vocabulary_of(
            kind_names(&self.ports.instruments),
            LabelsService.vocabulary(&self.ports.instruments).names(),
        )
    }
}
