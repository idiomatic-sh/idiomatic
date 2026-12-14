//! The provider recognizes Python files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.

use super::constants::PYTHON_SOURCE_WORD_COLUMNS;
use crate::domain::extras::types::Extra;
use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::lexical_facts::constants::{BUILTIN_ATTRIBUTES, MODULE_GLOBALS};
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::types::Built;
use crate::types::{PythonSemantics, SemanticProvider};

use crate::domain::model_view::types::QualifiedPath;

use crate::domain::model_view::types::{Analysed, ProviderWalk, PythonScratch, SemanticModel};
use crate::domain::node::types::{WalkBuffers, Walked, WalkedTree};
use crate::domain::nodes::types::Node;
use crate::domain::qualification::constants::{
    AMBIGUOUS, BUILTIN, BUILTIN_NAMES, LOCAL, UNRESOLVED,
};
use crate::domain::relations::types::PythonWalkFile;
use crate::domain::standard_library::types::TargetVersion;
use crate::domain::string_annotations::interface::StringAnnotations as _;
use crate::domain::string_annotations::service::StringAnnotationsService;

use crate::domain::string_annotations::types::{FormImports, FormSource};
use crate::domain::tokens::types::Token;
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::{PythonSourceKind, SyntaxSource, WalkOptions};
use crate::settings::Settings;
use crate::types::PythonPoint;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkScratch, WalkUseCase};
use ryo_language::{
    Count, CountName, Expansions, FieldRequest, FileRelation, FileTreeWriter, FixedNames,
    IdentifierTest, Instruments, MeasurementCount, NameText, OptionalCapability,
    ParseConfigurationIdentity, ParsedFile, ParsedVisitServicePort, PointName, Position,
    ProjectUse, Recognition, Relation, SkippedDirectory, SourcePath, SourceWords, TreeRead as _,
    UnknownName, WalkError, WalkRequest, WordForm, count_from_le_bytes, finished,
};
use std::collections::HashSet;
use strum::EnumCount as _;

use crate::domain::language::constants::STUB_EXTENSION;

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

/// Select stubs by a non-empty stem with the exact lowercase `.pyi` suffix.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn source_kind(path: SourcePath<'_>) -> PythonSourceKind {
    let name = <&str>::from(path)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    if name
        .rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && extension == STUB_EXTENSION)
    {
        PythonSourceKind::Stub
    } else {
        PythonSourceKind::Python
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

/// The ports the walk calls, which the edge injects.
pub(crate) struct WalkPorts<S, N, I: Instruments, B, F, L, A, E, R> {
    /// Interpolation rows for the standard format grammar.
    pub(crate) fstrings: <PythonSemantics as SemanticProvider<I>>::FStrings,
    /// Readers shared by direct and lazy file views.
    pub(crate) direct: crate::types::PythonWalk<I, R>,
    /// Binding writer for unkeyed demands.
    pub(crate) bindings: crate::domain::binding_facts::types::BindingWriter<I>,
    /// Lexical writer for unkeyed demands.
    pub(crate) lexical: crate::domain::lexical_facts::types::LexicalWriter<I>,
    /// Keyed semantic rows bound to the walk.
    pub(crate) keyed: crate::domain::keyed_rows::service::KeyedRowsService<
        I,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >,
    /// Lazy semantic stages selected by the provider.
    pub(crate) builder: <PythonSemantics as SemanticProvider<I>>::Builder,
    /// File-level evaluations writer.
    pub(crate) evaluations:
        crate::domain::annotation_evaluation::service::AnnotationEvaluationService<
            I,
            <PythonSemantics as SemanticProvider<I>>::Nodes,
        >,
    /// File-level terminals writer.
    pub(crate) terminals: crate::domain::terminal_facts::service::TerminalFactsService<
        I,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >,
    /// Whole-file expression shapes.
    pub(crate) shapes: crate::domain::shape_facts::service::ShapeFactsService<
        I,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >,
    /// Whole-file expression keys.
    pub(crate) keys: crate::domain::key_facts::service::KeyFactsService<
        I,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >,
    /// Renderer for individual syntax requests.
    pub(crate) renderer: crate::domain::rendering::service::RenderingService<I>,
    /// Whole-file expression types.
    pub(crate) types: crate::domain::type_facts::service::TypeFactsService<
        I,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >,
    /// File-level layout analysis.
    pub(crate) layout: crate::domain::layout_facts::service::LayoutFactsService<
        I,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >,
    /// The reader for the named indentation relation.
    pub(crate) indentation: crate::domain::indent_region::service::IndentRegionService<
        I,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: A,
    /// Classifies type expressions for each batch of string hosts.
    pub(crate) annotations:
        StringAnnotationsService<I, <PythonSemantics as SemanticProvider<I>>::Builder>,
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
    /// The model's and the fillers' buffers.
    pub(crate) file: PythonScratch,
    /// The imports of the file in hand that can name a typing form.
    pub(crate) forms: FormImports,
    /// The qualified name in hand while the walk asks what a name is.
    pub(crate) path: QualifiedPath,
    /// Reusable syntax-walk buffers handed to the syntax adapter and returned from file to file.
    pub(crate) walk: WalkBuffers,
}

impl Default for PythonWalkScratch {
    /// A worker's buffers, born with the fixed names the language states for the run: its fillers write each by its handle,
    /// the same word in every file, so no word is forgotten when a file begins.
    fn default() -> Self {
        let mut file = PythonScratch::default();
        file.model.words.get_mut().fixed.declared = fixed_names().0;
        Self {
            file,
            forms: FormImports::default(),
            path: QualifiedPath::default(),
            walk: WalkBuffers::default(),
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
        clear_and_shrink_vec(&mut self.walk.parents, elem_cap);
        clear_and_shrink_vec(&mut self.walk.ends, elem_cap);
        clear_and_shrink_vec(&mut self.walk.strings, aux_cap);
        clear_and_shrink_vec(&mut self.walk.imports, aux_cap);
        clear_and_shrink_vec(&mut self.walk.segments, aux_cap);
        clear_and_shrink_vec(&mut self.walk.open_ends, aux_cap);
        clear_and_shrink_vec(&mut self.walk.hosts, aux_cap);
        clear_and_shrink_vec(&mut self.forms.typing, aux_cap);
        clear_and_shrink_vec(&mut self.forms.generic, aux_cap);
        self.path.0.clear();
        if self.path.0.capacity() > SOFT_CAP_TEXT_BYTES {
            self.path.0.shrink_to(SOFT_CAP_TEXT_BYTES);
        }

        let buffers = &mut self.file.buffers;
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

impl<S, N, I, B, F, L, A, E, R: crate::types::RelationReaders<I>> WalkProviderServicePort
    for ProviderWalk<WalkPorts<S, N, I, B, F, L, A, E, R>>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionPort,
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

impl<S, N, I, B, F, L, A, E, R: crate::types::RelationReaders<I>, V> WalkUseCase
    for WalkUseCaseImpl<'_, '_, ProviderWalk<WalkPorts<S, N, I, B, F, L, A, E, R>>, V>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionPort,
    V: ParsedVisitServicePort<ProviderWalk<WalkPorts<S, N, I, B, F, L, A, E, R>>>,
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
        let buffers = std::mem::take(&mut scratch.walk);
        let emit_fields = FieldRequest::Wanted;
        let mut built = Built::default();
        let mut consume = |walked: Walked<'_, '_, '_, I>, hosts: &mut Vec<Position>| match walked {
            Walked::Strings(walked_tree) => {
                provider.type_hosts(scratch, &mut built, walked_tree, hosts);
            }
            Walked::Whole(written, walked_ast) => {
                let finish_mark = provider
                    .ports
                    .instruments
                    .enter(PointName::from(PythonPoint::WalkFinished));
                let finalized = finished(written);
                provider.ports.instruments.leave(finish_mark, &[]);
                elements_written =
                    u64::try_from(usize::from(finalized.element_count())).unwrap_or(u64::MAX);
                let target = scratch.file.model.target;
                let file_built = if walked_ast.segments.is_empty() {
                    built
                } else {
                    Built::default()
                };
                let mut walk_file = PythonWalkFile {
                    table: finalized,
                    ast: walked_ast,
                    file_id: request.file,
                    target,
                    model: &mut scratch.file.model,
                    built: file_built,
                    analysed: Analysed::default(),
                    buffers: &mut scratch.file.buffers,
                    typed: std::cell::OnceCell::new(),
                    bindings: &provider.ports.bindings,
                    lexical: &provider.ports.lexical,
                    keyed: &provider.ports.keyed,
                    builder: &provider.ports.builder,
                    evaluations: &provider.ports.evaluations,
                    terminals: &provider.ports.terminals,
                    shapes: &provider.ports.shapes,
                    keys: &provider.ports.keys,
                    renderer: &provider.ports.renderer,
                    types: &provider.ports.types,
                    layout: &provider.ports.layout,
                    indentation: &provider.ports.indentation,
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
            }
        };
        let source = SyntaxSource(<&[u8]>::from(request.source));
        let kind = source_kind(request.path);
        scratch.walk = provider.ports.syntax.read(
            source,
            WalkOptions {
                source_kind: kind,
                emit_fields,
            },
            tree,
            buffers,
            &mut consume,
        );
        provider.ports.instruments.leave(
            syntax_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_ELEMENTS),
                value: elements_written.into(),
            }],
        );
        Ok(())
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

impl<S, N, I, B, F, L, A, E, R: crate::types::RelationReaders<I>>
    ProviderWalk<WalkPorts<S, N, I, B, F, L, A, E, R>>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I>,
    N: NotesPort,
    I: Instruments,
    B: BraceFormatPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionPort,
{
    /// The places of the strings the walk met since it last asked that the language reads as type expressions.
    fn type_hosts(
        &self,
        scratch: &mut PythonWalkScratch,
        built: &mut Built,
        tree: &WalkedTree<'_>,
        hosts: &mut Vec<Position>,
    ) {
        *built = Built::default();
        hosts.clear();
        if tree.strings.is_empty() {
            return;
        }
        let strings_examined = u64::try_from(tree.strings.len()).unwrap_or(u64::MAX);
        let model_mark = self
            .ports
            .instruments
            .enter(PointName::from(PythonPoint::WalkModel));
        let typed = TypedTree {
            segments: &tree.segments,
            parents: &tree.parents,
            ends: &tree.ends,
            nodes: &tree.nodes,
            annotations: tree.annotations,
            declarations: tree.declarations,
        };
        self.ports
            .annotations
            .form_imports(typed, &tree.imports, &mut scratch.forms);
        self.ports.annotations.type_strings(
            &mut FormSource {
                tree: typed,
                imports: &scratch.forms,
                model: &mut scratch.file.model,
                built,
                path: &mut scratch.path,
            },
            &tree.strings,
            hosts,
        );
        self.ports.instruments.leave(
            model_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_STRINGS),
                value: strings_examined.into(),
            }],
        );
    }
}
