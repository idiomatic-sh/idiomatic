//! The provider recognizes TypeScript files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! Embedded readers locate TypeScript regions before parsing.

use super::readers::fills::interface::FillsServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::ScriptParserServicePort;
use crate::domain::file_view::types::{ParserScratch, ScriptInput, WalkBuffers};
use crate::domain::file_view::types::{PassState, TypeScriptFile, TypeScriptWalkFile};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::service::{kind_names, kind_of};
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::{Dialect, MaskedScript, PatternNode, ScriptSource, Stretch};
use crate::domain::tokens::types::Token;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::embedded::types::Markup;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::TypescriptPoint;
use ryo_language::walk::interface::SyntaxReadServicePort as _;
use ryo_language::walk::interface::{
    LanguageServicePort, WalkProviderServicePort, WalkScratch, WalkUseCase,
};
use ryo_language::{
    AbsenceCause, ByteSlice, Count, CountName, Coverage, Demand, Dictionary, Expansions,
    FieldNames, FileCompleteness, FileRelation, FileTree, FileTreeWriter, Fill, FillCompleteness,
    Fillers, FixedNames, Instruments, KindBits, MeasurementCount, NameText, NoSyntaxRenderer,
    OptionalCapability, ParseConfigurationIdentity, ParsedFile, ParsedVisitServicePort, PointName,
    ProjectUse, Recognition, Relation, RelationsItem, Rows, SkippedDirectory, SourcePath,
    SourceWords, SyntaxCompleteness, TextCarriage, TreeText as _, UnknownName, WalkError,
    WalkRequest, WalkVocabulary, count_from_le_bytes,
};
use strum::EnumCount as _;

/// Static dispatch over the language's embedded-script host adapters (such as `.vue` and `.svelte`).
pub(crate) trait EmbeddedReadersServicePort: Send + Sync + 'static {
    /// Whether any embedded adapter claims `path`.
    fn claims(&self, path: SourcePath<'_>) -> Recognition;

    /// Replace the worker's ranges and report whether a host adapter claimed the file.
    fn stretches(
        &self,
        path: SourcePath<'_>,
        source: ByteSlice<'_>,
        out: &mut Vec<Stretch>,
    ) -> Recognition;
}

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
fn markup_of(source: ByteSlice<'_>) -> Result<Markup<'_>, std::str::Utf8Error> {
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
pub(crate) struct WalkPorts<S, E, H, N, I, L, F, R, K, T, M>
where
    I: Instruments,
{
    /// Names in the selected syntax adapter's field-code order, including slot zero.
    pub(crate) fields: K,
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
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

/// Soft capacity retained in control-flow, decoded-entry, and sibling stacks between files.
pub(super) const SOFT_CAP_WALK_ITEMS: usize = 2_048;

/// Soft capacity retained in parsed regex pattern carrier lists between files.
const SOFT_CAP_PATTERNS: usize = 256;

/// Soft byte capacity retained per text buffer between files (`16 KiB`).
pub(super) const SOFT_CAP_TEXT_BYTES: usize = 16 * 1024;

/// Shrink an already-cleared `Vec` back to `cap` only when its capacity exceeds `cap`.
#[inline]
fn shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

/// Clears per-file syntax walk buffers and shrinks any buffer that grew past its soft cap.
fn clear_and_shrink_walk_buffers(buffers: &mut WalkBuffers) {
    let items_cap = Count::from(SOFT_CAP_WALK_ITEMS);
    let patterns_cap = Count::from(SOFT_CAP_PATTERNS);
    buffers.semantics.references.clear();
    shrink_vec(&mut buffers.semantics.references, items_cap);
    buffers.semantics.redeclarations.clear();
    shrink_vec(&mut buffers.semantics.redeclarations, items_cap);
    buffers.semantics.diagnostics.clear();
    shrink_vec(&mut buffers.semantics.diagnostics, patterns_cap);
    buffers.flow.blocks.clear();
    shrink_vec(&mut buffers.flow.blocks, items_cap);
    buffers.flow.edges.clear();
    shrink_vec(&mut buffers.flow.edges, items_cap);
    buffers.flow.steps.clear();
    shrink_vec(&mut buffers.flow.steps, items_cap);
    buffers.flow.members.clear();
    shrink_vec(&mut buffers.flow.members, items_cap);
    buffers.patterns.carriers.clear();
    shrink_vec(&mut buffers.patterns.carriers, patterns_cap);
    buffers.patterns.elements.clear();
    shrink_vec(&mut buffers.patterns.elements, items_cap);
    buffers.decoded.texts.0.clear();
    if buffers.decoded.texts.0.capacity() > SOFT_CAP_TEXT_BYTES {
        buffers.decoded.texts.0.shrink_to(SOFT_CAP_TEXT_BYTES);
    }
    buffers.decoded.places.clear();
    shrink_vec(&mut buffers.decoded.places, items_cap);
    buffers.sibling_pieces.clear();
    shrink_vec(&mut buffers.sibling_pieces, items_cap);
    buffers.open_nodes.clear();
    shrink_vec(&mut buffers.open_nodes, items_cap);
    buffers.sibling_kinds.clear();
    shrink_vec(&mut buffers.sibling_kinds, items_cap);
    buffers.sibling_starts.clear();
    shrink_vec(&mut buffers.sibling_starts, items_cap);
    buffers.sibling_ends.clear();
    shrink_vec(&mut buffers.sibling_ends, items_cap);
}

/// Reusable per-worker scratch kept across files so repeated walks do not reallocate buffers.
#[derive(Debug, Default)]
pub(crate) struct TypeScriptScratch<P> {
    /// Host ranges hold offsets only, so the worker never retains borrowed file data.
    pub(super) blocks: Vec<Stretch>,
    /// Masked host bytes borrowed by the parser and lazy passes for this walk.
    pub(super) script: MaskedScript,
    /// Per-file lazy indexes (bindings, expression shapes, line starts, word assembly buffer).
    pub(crate) model: ReadIndexes,
    /// Parser outputs and worker storage reused across file visits.
    pub(crate) parser: ParserScratch<P>,
}

impl<P: WalkScratch> WalkScratch for TypeScriptScratch<P> {
    fn reset_after_file(&mut self) {
        // The walk releases model indexes while it still has the active worker.
        self.blocks.clear();
        shrink_vec(&mut self.blocks, Count::from(SOFT_CAP_WALK_ITEMS));
        self.script.0.clear();
        shrink_vec(&mut self.script.0, Count::from(SOFT_CAP_TEXT_BYTES));
        clear_and_shrink_walk_buffers(&mut self.parser.walk);
        self.parser.projection.reset_after_file();
    }
}

/// One worker retains the selected parser, readers and instrumentation across files.
#[derive(Clone, Copy, Debug)]
pub(super) struct WalkProviderService<P> {
    /// The ports selected at the edge.
    ports: P,
}

impl<P> WalkProviderService<P> {
    /// Bind ports once before the worker is handed to the engine.
    pub(super) const fn new(ports: P) -> Self {
        Self { ports }
    }
}

/// Keep host dispatch on the worker that owns both format adapters.
impl<S, E, H, N, I, L, F, R, K, T, M> EmbeddedReadersServicePort
    for WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: ScriptParserServicePort<I>,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    K: FieldsServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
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
impl<S, E, H, N, I, L, F, R, K, T, M> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: ScriptParserServicePort<I>,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    K: FieldsServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    type Scratch = TypeScriptScratch<S::Projection>;
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, 'tree, Self, V>;

    const KIND_COUNT: Count = count_from_le_bytes(
        (Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT).to_le_bytes(),
    );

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

impl<S, E, H, N, I, L, F, R, K, T, M, V> WalkUseCase
    for WalkUseCaseImpl<'_, '_, WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M>>, V>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: ScriptParserServicePort<I>,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    K: FieldsServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
    V: ParsedVisitServicePort<WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M>>>,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = &mut *self.scratch;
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
        let walk_result = S::with_dialect(
            S::Reader::from((&provider.ports.syntax, &mut *tree, &mut scratch.parser)),
            dialect,
        )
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
        let opened = provider.ports.views.open(tree);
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

impl<'v, S, P, N, I> From<&'v mut TypeScriptWalkFile<'_, S, P, N, I>> for TypeScriptFile<'v, I> {
    /// Borrow just the syntax without running any lazy pass.
    fn from(file: &'v mut TypeScriptWalkFile<'_, S, P, N, I>) -> Self {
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
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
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
                _words: &mut Dictionary<I>,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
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

/// Shared completeness calculation from a finalized `FileTree`.
fn completeness_of(table: &FileTree<impl Instruments>) -> FileCompleteness {
    let whole = if usize::from(table.syntax_error_count()) == 0 {
        SyntaxCompleteness::Complete
    } else {
        SyntaxCompleteness::Incomplete
    };
    FileCompleteness {
        syntax: whole,
        lexical: whole,
    }
}

/// Shared fill-completeness calculation from a finalized `FileTree`.
fn fills_are_complete_of(table: &FileTree<impl Instruments>) -> FillCompleteness {
    if usize::from(table.syntax_error_count()) == 0 {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Shared token spelling carriage rule.
fn spells_of(kind: KindBits) -> TextCarriage {
    match kind_of(kind) {
        Kind::Token(_) | Kind::Extra(_) => TextCarriage::Carries,
        Kind::Node(_) | Kind::Pattern(_) => TextCarriage::Omitted,
    }
}

/// Shared vocabulary declaration for TypeScript.
fn vocabulary_of(kinds: ryo_language::WalkKinds, fields: FieldNames) -> WalkVocabulary {
    WalkVocabulary {
        kinds,
        fields,
        fixed: FixedNames(Vec::<NameText<'static>>::new()),
    }
}

impl<S, E, H, N, I, L, F, R, K, T, M> Fillers
    for WalkProviderService<WalkPorts<S, E, H, N, I, L, F, R, K, T, M>>
where
    L: Send + Sync + 'static,
    S: ScriptParserServicePort<I>,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    K: FieldsServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = TypeScriptWalkFile<'f, S, S::Projection, WalkNotes<N, F>, I>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(forward);

    each_absent!(absent);

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.table)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.ports.fills.coverage(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.table)
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|file, out| {
            let notes = file.notes;
            let note = notes.facts.noted(&TypeScriptFile::from(file));
            notes.codec.write(&note, out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        vocabulary_of(
            kind_names(&self.ports.instruments),
            self.ports.fields.names(),
        )
    }
}
