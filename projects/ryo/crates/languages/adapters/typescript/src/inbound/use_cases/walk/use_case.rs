//! The provider recognizes TypeScript files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! Embedded readers locate TypeScript regions before parsing.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::{FileView, OpenFile as _};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{
    PassState, TypeScriptFile, TypeScriptWalk, TypeScriptWalkFile,
};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::types::{PatternNode, ScriptSource, Scripting, Stretch, Written};
use crate::domain::tokens::types::Token;
use crate::outbound::embedded::types::{BlockLanguage, Markup};
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::{SyntaxSource, WalkBuffers};
use crate::types::TypescriptPoint;
use ryo_language::walk::interface::{
    LanguageServicePort, WalkProviderServicePort, WalkScratch, WalkUseCase,
};
use ryo_language::{
    ByteSlice, Count, CountName, Expansions, FileRelation, FileTreeWriter, FillItem, Instruments,
    MeasurementCount, OptionalCapability, ParseConfigurationIdentity, ParsedFile,
    ParsedVisitServicePort, PointName, ProjectUse, Recognition, Relation, SkippedDirectory,
    SourcePath, SourceWords, UnknownName, WalkError, WalkRequest, count_from_le_bytes,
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

/// Converts embedded adapter blocks into domain `Stretch` values.
pub(crate) fn blocks_to_stretches<'a>(
    blocks: &crate::outbound::embedded::types::Blocks<'a>,
) -> Vec<Stretch<'a>> {
    blocks
        .0
        .iter()
        .map(|block| Stretch {
            start: Count::from(block.start.0),
            text: ByteSlice::from(block.text.0.as_bytes()),
            written: match block.dialect {
                BlockLanguage::Script => Written::Script,
                BlockLanguage::TypeScript => Written::TypeScript,
                BlockLanguage::Tsx => Written::Tsx,
            },
        })
        .collect()
}

/// Accept only complete UTF-8 hosts so extracted spans always refer to the original bytes.
pub(crate) fn markup_of(source: ByteSlice<'_>) -> Result<Markup<'_>, std::str::Utf8Error> {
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

/// Associate each relation with its reader on the worker.
macro_rules! readers {
    ($( $name:ident: $relation:ident; )*) => {
        /// The readers a TypeScript walk borrows to answer relation requests.
        pub(crate) trait RelationReadersServicePort<I: Instruments>: Send + Sync + 'static {
            $(
                #[doc = concat!("Reader for ", stringify!($relation), ".")]
                fn $name(&self) -> &impl for<'f> FillItem<Instruments = I, Relation = ryo_language::$relation, File<'f> = TypeScriptFile<'f, I>>;
            )*
        }

        /// The concrete reader choices supplied by the worker factory.
        pub(crate) struct RelationReaders<$($relation),*> {
            $(
                #[doc = concat!("Reader for ", stringify!($relation), ".")]
                pub(crate) $name: $relation,
            )*
        }

        impl<I, $($relation),*> RelationReadersServicePort<I> for RelationReaders<$($relation),*>
        where
            I: Instruments,
            $($relation: for<'f> FillItem<Instruments = I, Relation = ryo_language::$relation, File<'f> = TypeScriptFile<'f, I>> + Send + Sync + 'static),*
        {
            $(
                fn $name(&self) -> &impl for<'f> FillItem<Instruments = I, Relation = ryo_language::$relation, File<'f> = TypeScriptFile<'f, I>> {
                    &self.$name
                }
            )*
        }
    };
}

readers! {
    comment: Comment;
    numeric_literal: NumericLiteral;
    string_literal: StringLiteral;
    parameter: Parameter;
    call_argument: CallArgument;
    function: Function;
    compiler_feature: CompilerFeature;
    decorates: Decorates;
    static_import: StaticImport;
    defines: Defines;
    reference: Reference;
    scope: Scope;
    annotates: Annotates;
    assigns: Assigns;
    directive: Directive;
    static_call: StaticCall;
    visibility: Visibility;
    inherits: Inherits;
    expression_shape: ExpressionShape;
    resolves: Resolves;
    binding_read: BindingRead;
    binding_use: BindingUse;
    syntax_error: SyntaxError;
    flow_block: FlowBlock;
    flow_edge: FlowEdge;
    flow_member: FlowMember;
    flow_step: FlowStep;
    pattern_syntax: PatternSyntax;
    pattern_child: PatternChild;
    pattern_parse: PatternParse;
    source_location: SourceLocation;
}

/// Collaborators injected into the TypeScript walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, E, N, I, L, F, R>
where
    I: Instruments,
{
    /// Relation readers bound when the worker opens.
    pub(crate) readers: R,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Opens the shared tree for all lazy relation views.
    pub(crate) views: <FileViewService as FileView>::Opener<I>,
    /// The parser that reads TypeScript text into the tree.
    pub(crate) syntax: S,
    /// The adapters that find TypeScript blocks in files of other formats, such as `.vue` and `.svelte`.
    pub(crate) embedded: E,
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
pub(crate) fn clear_and_shrink_walk_buffers(buffers: &mut WalkBuffers) {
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

/// Reusable per-worker scratch kept across files so repeated walks do not reallocate buffers.
#[derive(Debug, Default)]
pub(crate) struct TypeScriptScratch<P = ()> {
    /// Per-file lazy indexes (bindings, expression shapes, line starts, word assembly buffer).
    pub(crate) model: ReadIndexes,
    /// Per-file syntax-adapter buffers (lazy semantics/flow/patterns, decoded tokens, sibling stacks).
    pub(crate) walk: WalkBuffers,
    /// Per-file projection scratch owned by the `SyntaxOutboundPort` adapter.
    pub(crate) syntax: P,
}

impl<P: WalkScratch> WalkScratch for TypeScriptScratch<P> {
    fn reset_after_file(&mut self) {
        ModelService.clear(&mut self.model);
        clear_and_shrink_walk_buffers(&mut self.walk);
        self.syntax.reset_after_file();
    }
}

/// Walk provider for TypeScript.
impl<S, E, N, I, L, F, R> WalkProviderServicePort for TypeScriptWalk<WalkPorts<S, E, N, I, L, F, R>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    E: EmbeddedReaders,
    R: RelationReadersServicePort<I>,
    N: NotesPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    type Scratch = TypeScriptScratch<S::Scratch>;
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, 'tree, Self, V>;

    const KIND_COUNT: Count = count_from_le_bytes(
        (Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT).to_le_bytes(),
    );

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if self.ports.language.recognizes(path) == Recognition::Reads
            || self.ports.embedded.claims(path) == Recognition::Reads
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

impl<S, E, N, I, L, F, R, V> WalkUseCase
    for WalkUseCaseImpl<'_, '_, TypeScriptWalk<WalkPorts<S, E, N, I, L, F, R>>, V>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    E: EmbeddedReaders,
    R: RelationReadersServicePort<I>,
    N: NotesPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
    V: ParsedVisitServicePort<TypeScriptWalk<WalkPorts<S, E, N, I, L, F, R>>>,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = &mut *self.scratch;
        let stretches = {
            let mark = provider
                .ports
                .instruments
                .enter(PointName::from(TypescriptPoint::Recognize));
            let found = provider
                .ports
                .embedded
                .stretches(request.path, request.source);
            provider.ports.instruments.leave(mark, &[]);
            found
        };
        let script_source = match stretches.as_deref() {
            Some(blocks)
                if provider.ports.language.recognizes(request.path) == Recognition::Declines =>
            {
                ScriptSource::Embedded {
                    bytes: request.source,
                    blocks,
                }
            }
            _ => ScriptSource::Native(request.path),
        };
        if Recognition::from(script_source) != Recognition::Reads {
            return Err(WalkError::Unsupported);
        }
        let scripting = Scripting::from(script_source);
        let (script_bytes, dialect) = match &scripting {
            Scripting::Own(dialect) => (request.source, *dialect),
            Scripting::Script(owned, dialect) => (owned.as_slice(), *dialect),
        };
        let syntax_mark = provider
            .ports
            .instruments
            .enter(PointName::from(TypescriptPoint::Syntax));
        let walk_result = provider.ports.syntax.read(
            SyntaxSource(<&[u8]>::from(script_bytes)),
            dialect,
            tree,
            &mut scratch.walk,
            &mut scratch.syntax,
        );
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
        ModelService.clear(&mut scratch.model);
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
                syntax: &provider.ports.syntax,
                notes: &provider.ports.notes,
            };
            self.visit.visit(ParsedFile {
                tree: table,
                request,
                model: &mut file,
            });
        }
        Ok(())
    }
}
