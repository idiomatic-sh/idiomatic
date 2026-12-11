//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files are TypeScript,
//! searches embedded markup adapters, drives the syntax port into the numbered `FileTreeWriter`, and lends the file to `FileVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TypeScriptFile, TypeScriptWalk, TypeScriptWalkFile};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::language::service::{reading_of, reads, recognized};
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::types::{PatternNode, Scripting, Stretch, Written};
use crate::domain::tokens::types::Token;
use crate::outbound::embedded::types::{BlockLanguage, Markup};
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{
    FlowPresence, FlowWant, PatternWant, SemanticWant, SyntaxSource, WalkBuffers, Wants,
};
use crate::types::TypescriptPoint;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, Connection as _, ConnectionService, Count, CountName, Expansions, FileFacts,
    FileRelation, FileTreeWriter, FileVisit, Instruments, LanguageNaming, MeasurementCount,
    OptionalCapability, ParseConfigurationIdentity, PointName, ProjectUse, Recognition, Relation,
    RelationNeeds, SkippedDirectory, SourcePath, SourceWords, TreeRead as _, UnknownName,
    WalkError, WalkRequest, count_from_le_bytes, finished,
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

/// Helper converting borrowed source bytes to `Markup` for an embedded adapter.
pub(crate) fn markup_of(source: ByteSlice<'_>) -> Markup<'_> {
    Markup(std::str::from_utf8(<&[u8]>::from(source)).unwrap_or_default())
}

/// Collaborators injected into the TypeScript walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, E, N, I> {
    /// The parser that reads TypeScript text into the tree.
    pub(crate) syntax: S,
    /// The adapters that find TypeScript blocks in files of other formats, such as `.vue` and `.svelte`.
    pub(crate) embedded: E,
    /// The per-file notes codec, composed once at link time.
    pub(crate) notes: N,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

/// Soft capacity retained in control-flow, decoded-entry, and sibling stacks between files.
const SOFT_CAP_WALK_ITEMS: usize = 4_096;

/// Soft capacity retained in parsed regex pattern carrier lists between files.
const SOFT_CAP_PATTERNS: usize = 256;

/// Soft byte capacity retained in decoded token text arena between files (`32 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 32 * 1024;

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
    buffers.flow.blocks.clear();
    shrink_vec(&mut buffers.flow.blocks, items_cap);
    buffers.flow.edges.clear();
    shrink_vec(&mut buffers.flow.edges, items_cap);
    buffers.flow.steps.clear();
    shrink_vec(&mut buffers.flow.steps, items_cap);
    buffers.flow.members.clear();
    shrink_vec(&mut buffers.flow.members, items_cap);
    buffers.has_flow = FlowPresence::Absent;
    buffers.patterns.clear();
    shrink_vec(&mut buffers.patterns, patterns_cap);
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
pub(crate) struct TypeScriptScratch {
    /// Per-file lazy indexes (bindings, expression shapes, line starts, word assembly buffer).
    pub(crate) model: ReadIndexes,
    /// Per-file syntax-adapter buffers (flow facts, pattern carriers, decoded tokens, sibling stacks).
    pub(crate) walk: WalkBuffers,
}

/// Computes optional syntax-walk `Wants` from the requested relation needs.
fn wants_of(needs: RelationNeeds<'_>) -> Wants {
    let flow = if [
        Relation::FlowBlock,
        Relation::FlowEdge,
        Relation::FlowMember,
        Relation::FlowStep,
    ]
    .iter()
    .any(|relation| needs.0.contains(relation))
    {
        FlowWant::Needed
    } else {
        FlowWant::Omitted
    };
    let patterns = if [
        Relation::PatternSyntax,
        Relation::PatternChild,
        Relation::PatternParse,
    ]
    .iter()
    .any(|relation| needs.0.contains(relation))
    {
        PatternWant::Needed
    } else {
        PatternWant::Omitted
    };
    let semantics = if flow == FlowWant::Needed
        || patterns == PatternWant::Needed
        || [
            Relation::BindingRead,
            Relation::BindingUse,
            Relation::Resolves,
        ]
        .iter()
        .any(|relation| needs.0.contains(relation))
    {
        SemanticWant::Needed
    } else {
        SemanticWant::Omitted
    };
    Wants {
        flow,
        patterns,
        semantics,
    }
}

/// Maps `WalkRequest` and optional embedded stretches onto a `SyntaxPort::read` call.
fn read_syntax<S>(
    syntax: &S,
    request: WalkRequest<'_>,
    stretches: Option<&[Stretch<'_>]>,
    tree: &mut FileTreeWriter<'_>,
    wants: Wants,
    buffers: &mut WalkBuffers,
) -> Result<(), WalkError>
where
    S: SyntaxPort,
{
    match reading_of(request.path, request.source, stretches) {
        Scripting::Own(dialect) => syntax.read(
            SyntaxSource(<&[u8]>::from(request.source)),
            dialect,
            tree,
            wants,
            buffers,
        ),
        Scripting::Script(script, dialect) => syntax.read(
            SyntaxSource(<&[u8]>::from(script.as_slice())),
            dialect,
            tree,
            wants,
            buffers,
        ),
    }
}

/// Walk use case implementation for TypeScript.
impl<S, E, N, I> WalkUseCase for TypeScriptWalk<WalkPorts<S, E, N, I>>
where
    S: SyntaxPort + 'static,
    E: EmbeddedReaders,
    N: NotesPort + 'static,
    I: Instruments,
{
    type Scratch = TypeScriptScratch;

    const KIND_COUNT: Count = count_from_le_bytes(
        (Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT).to_le_bytes(),
    );

    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition {
        match naming {
            LanguageNaming::Named => Recognition::Declines,
            LanguageNaming::Detected => {
                if reads(path) == Recognition::Reads
                    || self.ports.embedded.claims(path) == Recognition::Reads
                {
                    Recognition::Reads
                } else {
                    Recognition::Declines
                }
            }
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

    fn walk(
        &self,
        request: WalkRequest<'_>,
        needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        scratch: &mut TypeScriptScratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        let stretches = {
            let mark = self
                .ports
                .instruments
                .enter(PointName::from(TypescriptPoint::WalkRecognize));
            let found = self.ports.embedded.stretches(request.path, request.source);
            self.ports.instruments.leave(mark, &[]);
            found
        };
        let recognition = recognized(reads(request.path), stretches.as_deref());
        if request.naming == LanguageNaming::Detected && recognition != Recognition::Reads {
            return Err(WalkError::Unsupported);
        }
        let wants = wants_of(needs);
        let syntax_mark = self
            .ports
            .instruments
            .enter(PointName::from(TypescriptPoint::WalkSyntax));
        let walk_result = read_syntax(
            &self.ports.syntax,
            request,
            stretches.as_deref(),
            tree,
            wants,
            &mut scratch.walk,
        );
        if let Err(err) = walk_result {
            clear_and_shrink_walk_buffers(&mut scratch.walk);
            self.ports.instruments.leave(
                syntax_mark,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: 0_u64.into(),
                }],
            );
            return Err(err);
        }
        let finish_mark = self
            .ports
            .instruments
            .enter(PointName::from(TypescriptPoint::WalkFinished));
        let table = finished(tree);
        self.ports.instruments.leave(finish_mark, &[]);
        let elements = u64::try_from(usize::from(table.element_count())).unwrap_or(u64::MAX);
        self.ports.instruments.leave(
            syntax_mark,
            &[MeasurementCount {
                name: CountName::from(COUNT_ELEMENTS),
                value: elements.into(),
            }],
        );
        ModelService.clear(&mut scratch.model);
        {
            let flow_view = match scratch.walk.has_flow {
                FlowPresence::Present => Some(&scratch.walk.flow),
                FlowPresence::Absent => None,
            };
            let mut file = TypeScriptWalkFile {
                view: TypeScriptFile {
                    table,
                    source: request.source,
                    file: request.file,
                    model: &mut scratch.model,
                    flow: flow_view,
                    patterns: &scratch.walk.patterns,
                    decoded: &scratch.walk.decoded,
                },
                notes: &self.ports.notes,
            };
            let mut source =
                ConnectionService.file_source::<Self, I>(&mut file, &self.ports.instruments);
            visit.visit(FileFacts {
                tree: table,
                source: request.source,
                file: request.file,
                path: request.path,
                facts: &mut source,
            });
        }
        ModelService.clear(&mut scratch.model);
        clear_and_shrink_walk_buffers(&mut scratch.walk);
        Ok(())
    }
}
