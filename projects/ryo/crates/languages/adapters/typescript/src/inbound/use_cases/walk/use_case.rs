//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files are TypeScript,
//! searches embedded markup adapters, drives the syntax port into the numbered `FileTreeWriter`, and lends the file to `ParsedVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::fact_notes::interface::FactNotes;
use crate::domain::file_view::interface::OpenFile;
use crate::domain::file_view::types::{PassState, TypeScriptWalk, TypeScriptWalkFile};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::model::interface::Model;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::types::{PatternNode, Scripting, Stretch};
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{SyntaxSource, WalkBuffers};
use crate::types::TypescriptPoint;
use ryo_language::walk::interface::{WalkScratch, WalkUseCase};
use ryo_language::{
    ByteSlice, Count, CountName, Expansions, FileRelation, FileTreeWriter, Instruments,
    MeasurementCount, OptionalCapability, ParseConfigurationIdentity, ParsedFile, ParsedVisit,
    PointName, ProjectUse, Recognition, Relation, SkippedDirectory, SourcePath, SourceWords,
    UnknownName, WalkError, WalkRequest, count_from_le_bytes,
};
use strum::EnumCount as _;

/// Static dispatch over the language's embedded-script host adapters (such as `.vue` and `.svelte`).
pub(crate) trait EmbeddedReaders: Send + Sync + 'static {
    /// Whether any embedded adapter claims `path`.
    fn claims(&self, path: SourcePath<'_>) -> Recognition;

    /// Extracts script stretches from `source` when an embedded adapter claims `path`, returning `None` if unclaimed.
    fn stretches<'a>(
        &self,
        path: SourcePath<'_>,
        source: ByteSlice<'a>,
    ) -> Option<Vec<Stretch<'a>>>;
}

/// Decide which original or extracted program to parse.
pub(crate) trait ScriptSelection: Send + Sync + 'static {
    /// Does this path name either a native file or an accepted host?
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
    /// Select bytes and dialect, rejecting claimed hosts without supported scripts.
    fn select(&self, path: SourcePath<'_>, source: ByteSlice<'_>) -> Result<Scripting, WalkError>;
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
pub(crate) struct WalkPorts<S, E, N, I, V, F, M, D, W, C, G> {
    /// Vocabulary and spelling rules for the selected grammar.
    pub(crate) grammar: G,
    /// Select lazy regex passes from the syntax tree.
    pub(crate) carriers: C,
    /// Ordered vocabulary from the selected grammar.
    pub(crate) fields: W,
    /// Dispatch for the relation items of this worker.
    pub(crate) fills: D,
    /// Opens the shared tree for all lazy relation views.
    pub(crate) views: V,
    /// Prepares the per-file indexes before the visitor receives the file.
    pub(crate) model: M,
    /// The parser that reads TypeScript text into the tree.
    pub(crate) syntax: S,
    /// Program selection for native and embedded files.
    pub(crate) scripts: E,
    /// The per-file note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, F>,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

/// Soft capacity retained in control-flow, decoded-entry, and sibling stacks between files.
const SOFT_CAP_WALK_ITEMS: usize = 2_048;

/// Soft capacity retained in parsed regex pattern carrier lists between files.
const SOFT_CAP_PATTERNS: usize = 256;

/// Soft byte capacity retained in decoded token text arena between files (`16 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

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
    if buffers.decoded.texts.0.capacity() > SOFT_CAP_DECODED_BYTES {
        buffers.decoded.texts.0.shrink_to(SOFT_CAP_DECODED_BYTES);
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

/// The wrapper creates empty scratch before the first request and resets it after each walk.
#[derive(Debug)]
enum Visit<M> {
    /// No walk is pending cleanup.
    Idle,
    /// The walk's selected model must clear its indexes, even on error.
    Active(M),
}

/// Reusable per-worker scratch kept across files so repeated walks do not reallocate buffers.
#[derive(Debug)]
pub(crate) struct TypeScriptScratch<P, M> {
    /// Model selected by the current walk.
    visit: Visit<M>,
    /// Per-file lazy indexes (bindings, expression shapes, line starts, word assembly buffer).
    pub(crate) model: ReadIndexes,
    /// Per-file syntax-adapter buffers (lazy semantics/flow/patterns, decoded tokens, sibling stacks).
    pub(crate) walk: WalkBuffers,
    /// Per-file projection scratch owned by the `SyntaxPort` adapter.
    pub(crate) syntax: P,
}

impl<P: Default, M> Default for TypeScriptScratch<P, M> {
    fn default() -> Self {
        Self {
            visit: Visit::Idle,
            model: ReadIndexes::default(),
            walk: WalkBuffers::default(),
            syntax: P::default(),
        }
    }
}

impl<P: WalkScratch, M: Model + Send + 'static> WalkScratch for TypeScriptScratch<P, M> {
    fn reset_after_file(&mut self) {
        if let Visit::Active(model) = core::mem::replace(&mut self.visit, Visit::Idle) {
            model.clear(&mut self.model);
        }
        clear_and_shrink_walk_buffers(&mut self.walk);
        self.syntax.reset_after_file();
    }
}

/// Walk use case implementation for TypeScript.
impl<S, E, N, I, V, F, M, D, W, C, G> WalkUseCase
    for TypeScriptWalk<WalkPorts<S, E, N, I, V, F, M, D, W, C, G>>
where
    Self: for<'f> ryo_language::Fillers<
            Instruments = I,
            File<'f> = TypeScriptWalkFile<'f, S, S::Scratch, WalkNotes<N, F>, I, C>,
        >,
    S: SyntaxPort<I> + 'static,
    E: ScriptSelection,
    N: NotesPort + 'static,
    V: OpenFile<I> + Send + Sync + 'static,
    F: FactNotes + Send + Sync + 'static,
    M: Model + Clone + Send + Sync + 'static,
    I: Instruments,
{
    type Scratch = TypeScriptScratch<S::Scratch, M>;

    const KIND_COUNT: Count = count_from_le_bytes(
        (Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT).to_le_bytes(),
    );

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        self.ports.scripts.recognizes(path)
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

    fn walk(
        &self,
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_, I>,
        scratch: &mut Self::Scratch,
        visit: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        scratch.visit = Visit::Active(self.ports.model.clone());
        let scripting = self.ports.scripts.select(request.path, request.source)?;
        let (script_bytes, dialect) = match &scripting {
            Scripting::Own(dialect) => (request.source, *dialect),
            Scripting::Script(owned, dialect) => (owned.as_slice(), *dialect),
        };
        let syntax_mark = self
            .ports
            .instruments
            .enter(PointName::from(TypescriptPoint::WalkSyntax));
        let walk_result = self.ports.syntax.read(
            SyntaxSource(<&[u8]>::from(script_bytes)),
            dialect,
            tree,
            &mut scratch.walk,
            &mut scratch.syntax,
        );
        if let Err(err) = walk_result {
            self.ports.instruments.leave(
                syntax_mark,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: 0_u64.into(),
                }],
            );
            return Err(err);
        }
        let opened = self.ports.views.open(tree);
        let table = opened.table;
        let elements = u64::try_from(usize::from(opened.elements)).unwrap_or(u64::MAX);
        self.ports.instruments.leave(
            syntax_mark,
            &[MeasurementCount {
                name: CountName::from(COUNT_ELEMENTS),
                value: elements.into(),
            }],
        );
        self.ports.model.clear(&mut scratch.model);
        {
            let mut file = TypeScriptWalkFile {
                table,
                source: request.source,
                script: script_bytes,
                dialect,
                file: request.file,
                model: &mut scratch.model,
                decoded: &scratch.walk.decoded,
                semantics_buf: &mut scratch.walk.semantics,
                semantics_ready: PassState::Unloaded,
                flow_buf: &mut scratch.walk.flow,
                flow_graph_ready: PassState::Unloaded,
                flow_nodes_ready: PassState::Unloaded,
                patterns_buf: &mut scratch.walk.patterns,
                patterns_ready: PassState::Unloaded,
                syntax_scratch: &mut scratch.syntax,
                syntax: &self.ports.syntax,
                carriers: &self.ports.carriers,
                notes: &self.ports.notes,
            };
            visit.visit(ParsedFile {
                tree: table,
                source: request.source,
                file: request.file,
                path: request.path,
                state: &mut file,
            });
        }
        Ok(())
    }
}
