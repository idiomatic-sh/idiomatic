//! The types of the `file_view` concept: the language as the engine's walk names it, and the view of one walked file the fillers read.
use crate::domain::model::types::ReadIndexes;
use crate::domain::syntax::types::{Dialect, Kind, PatternNode};
use ryo_language::ByteSpan;
use ryo_language::ChildOrdinal;
use ryo_language::Count;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::author::concepts::flow::types::FlowBlockFact;
use ryo_language::author::concepts::flow::types::FlowEdgeFact;
use ryo_language::author::concepts::flow::types::FlowMemberFact;
use ryo_language::author::concepts::flow::types::FlowStepFact;
use ryo_language::author::types::ByteSlice;

/// The control-flow facts of a file as the parser's semantic pass drafted them, each node as its id in the numbered table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FlowFacts {
    /// Every block, numbered from zero in this order.
    pub blocks: Vec<FlowBlockFact>,
    /// Every edge, by block numbers.
    pub edges: Vec<FlowEdgeFact>,
    /// Every step that is a node.
    pub steps: Vec<FlowStepFact>,
    /// Every node's block.
    pub members: Vec<FlowMemberFact>,
}

/// Zero-based ordinal of a token within a file's token list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TokenOrdinal(pub u32);

/// Contiguous decoded-text buffer holding decoded token values back to back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TokenTextPool(pub String);

/// Place of one decoded token value inside `TokenTextPool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecodedEntry {
    /// Token ordinal within the file's token list.
    pub token: TokenOrdinal,
    /// Start byte offset in `TokenTextPool`.
    pub start: Offset,
    /// End byte offset in `TokenTextPool`.
    pub end: Offset,
}

/// The values the parser decoded for tokens (a string's characters, a name with escapes), kept beside the table: the table's own
/// word of a token is its spelling in the source, as the old reading's text of a token is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TokenSpellings {
    /// The decoded values, one after another.
    pub texts: TokenTextPool,
    /// Where each is: the token's place among the file's tokens, and the bounds of its value in `texts`; in token order.
    pub places: Vec<DecodedEntry>,
}

/// Regular-expression flags string carried on a pattern carrier.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PatternFlagText(pub String);

/// Refusal diagnostic text produced by the regular-expression parser.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PatternRefusal(pub String);

/// Whether a regular-expression parser refusal targets the flags rather than the pattern body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PatternFlagStatus {
    /// Flags were accepted (any refusal applies to the pattern body).
    #[default]
    Accepted,
    /// Refusal diagnostic points inside the flags span.
    Refused,
}

/// What the library made of one carrier's pattern, as the walk wrote it: the pattern's elements are in the table under the carrier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CarrierFacts {
    /// The carrier's element.
    pub host: Position,
    /// The flags the pattern was read with.
    pub flags: PatternFlagText,
    /// The library's message when it refused the pattern or the flags.
    pub refusal: Option<PatternRefusal>,
    /// Whether the message is about the flags.
    pub flag_status: PatternFlagStatus,
    /// Where the library refused, when it said.
    pub place: Option<ByteSpan>,
}

/// Reference flags and optional declaration offset for one identifier reference position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReferenceFact {
    /// Element position in `FileColumns` (`Node::Identifier` or `Node::JSXIdentifier`).
    pub at: Position,
    /// Start byte offset of the resolved declaration, when bound in this file.
    pub declaration: Option<Offset>,
    /// Reference usage context (`"value"`, `"write"`, `"read-write"`, or `"type"`).
    pub flags: NameText<'static>,
}

/// Redeclaration pointer for one redeclared binding identifier position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RedeclarationFact {
    /// Element position in `FileColumns` (`Node::Identifier`).
    pub at: Position,
    /// Start byte offset of the primary declaration of the same symbol.
    pub first: Offset,
}

/// Diagnostic text carried by one lazily computed semantic early error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DiagnosticMessage(pub String);

/// One semantic early-error diagnostic collected lazily by `oxc_semantic`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SemanticDiagnostic {
    /// Diagnostic byte span in source text.
    pub span: ByteSpan,
    /// Diagnostic message text.
    pub message: DiagnosticMessage,
}

/// Lazily computed `oxc_semantic` binding facts and semantic early errors for one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SemanticFacts {
    /// Reference facts sorted by `at` (`Position`) for O(log N) lookup.
    pub references: Vec<ReferenceFact>,
    /// Redeclaration facts sorted by `at` (`Position`) for O(log N) lookup.
    pub redeclarations: Vec<RedeclarationFact>,
    /// Semantic early errors reported by `oxc_semantic::SemanticBuilder::with_check_syntax_error(true)`.
    pub diagnostics: Vec<SemanticDiagnostic>,
}

/// Whether a pattern element's parent is a `CharacterClassRange` (selecting `min`/`max` field names).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PatternParentKind {
    /// Any parent other than a `CharacterClassRange`.
    #[default]
    Other,
    /// Parent is a `PatternNode::CharacterClassRange`.
    Range,
}

/// Whether a pattern element sits directly under its carrier or nested under another pattern node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PatternNesting {
    /// Root `Pattern` node directly under its carrier literal.
    #[default]
    Root,
    /// Nested under another pattern element.
    Nested,
}

/// Lifecycle state of one independent lazy analysis pass on a visited file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PassState {
    /// Pass has not been materialized for the current file.
    #[default]
    Unloaded,
    /// Pass has been materialized into its scratch buffer for the current file.
    Loaded,
}

/// One synthetic regular-expression pattern AST node produced lazily by `oxc_regular_expression`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PatternElementFact {
    /// Synthetic position in the high-bit namespace (`0xC000_0000 + index`).
    pub id: Position,
    /// Carrier literal position in `FileColumns`.
    pub carrier: Position,
    /// Parent pattern element position, or `carrier` for the root `Pattern` node.
    pub parent: Position,
    /// Zero-based sibling ordinal under `parent`.
    pub ordinal: ChildOrdinal,
    /// Pattern node kind (`PatternNode`).
    pub kind: PatternNode,
    /// Byte span in the file's source text.
    pub span: ByteSpan,
    /// Numeric value (`Character::value` or `IndexedReference::index`), `0` otherwise.
    pub value: Integer,
    /// Whether `parent` is a `PatternNode::CharacterClassRange` (for `min`/`max` field naming).
    pub parent_kind: PatternParentKind,
    /// Whether `parent` is another pattern element or the carrier literal.
    pub nesting: PatternNesting,
}

/// Lazily computed regular-expression carrier outcomes and synthetic pattern nodes for one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PatternFacts {
    /// Outcome of every regex carrier (`PatternParse`).
    pub carriers: Vec<CarrierFacts>,
    /// Synthetic pattern AST nodes in pre-order (`PatternSyntax`, `PatternChild`, `SourceLocation`).
    pub elements: Vec<PatternElementFact>,
}

/// One walked file as the fillers read it: its numbered file tree and its text. Reusable indexes,
/// semantics, flow, patterns, and decoded token buffers are borrowed from the walk scratch so
/// repeated files do not reallocate them.
#[derive(Debug)]
pub(crate) struct TypeScriptFile<'f> {
    /// The file's finished tree.
    pub table: &'f FileColumns,
    /// The file's bytes.
    pub source: ByteSlice<'f>,
    /// The file's number.
    pub file: FileId,
    /// The indexes the readers of the file build on the first read that asks.
    pub model: &'f mut ReadIndexes,
    /// Lazily populated `oxc_semantic` binding facts and semantic early errors.
    pub semantics: Option<&'f SemanticFacts>,
    /// Lazily populated control-flow facts.
    pub flow: Option<&'f FlowFacts>,
    /// Lazily populated regular-expression carrier outcomes and synthetic pattern elements.
    pub patterns: Option<&'f PatternFacts>,
    /// The values the parser decoded for tokens.
    pub decoded: &'f TokenSpellings,
}

/// Per-file syntax tree and reusable lazy-pass buffers lent for the duration of a file visit.
#[derive(Debug)]
pub(crate) struct TypeScriptWalkState<'f, P> {
    /// Finalized engine file tree (syntax-only walk output).
    pub table: &'f FileColumns,
    /// Original file bytes handed to `WalkRequest`.
    pub source: ByteSlice<'f>,
    /// Script bytes and grammar selected once for all passes.
    pub script: ScriptInput<'f>,
    /// File identifier for the run.
    pub file: FileId,
    /// Reusable per-file reader indexes.
    pub model: &'f mut ReadIndexes,
    /// Decoded token spellings from the syntax walk.
    pub decoded: &'f TokenSpellings,
    /// Reusable scratch buffer holding lazily computed `SemanticFacts`.
    pub semantics_buf: &'f mut SemanticFacts,
    /// Independent lazy state guarding `semantics_buf`.
    pub semantics_ready: PassState,
    /// Reusable scratch buffer holding lazily computed `FlowFacts`.
    pub flow_buf: &'f mut FlowFacts,
    /// Independent lazy state guarding `flow_buf.blocks` and `flow_buf.edges`.
    pub flow_graph_ready: PassState,
    /// Independent lazy state guarding `flow_buf.steps` and `flow_buf.members`.
    pub flow_nodes_ready: PassState,
    /// Reusable scratch buffer holding lazily computed `PatternFacts`.
    pub patterns_buf: &'f mut PatternFacts,
    /// Independent lazy state guarding `patterns_buf`.
    pub patterns_ready: PassState,
    /// Reusable syntax-adapter scratch lent for lazy semantic/CFG passes.
    pub syntax_scratch: &'f mut P,
}

/// Finalized tree and the number of elements available to the lazy file views.
#[derive(Debug)]
pub(crate) struct OpenedTree<'f> {
    /// Numbered tree with the writer's pending nodes and postings completed.
    pub table: &'f FileColumns,
    /// Count recorded for the enclosing syntax operation.
    pub elements: Count,
}

/// The native source or a masked host script and the grammar used to read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScriptInput<'a> {
    /// Source bytes at their original file offsets.
    pub text: ByteSlice<'a>,
    /// The grammar selected by the walk.
    pub dialect: Dialect,
}

/// Opaque handle stored in `WalkBuffers::sibling_pieces` while writing a node's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SiblingHandle(pub u32);

/// Which control-flow facts a lazy `SyntaxOutboundPort::read_flow` invocation materializes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FlowScope {
    /// Only basic blocks and CFG edges (`flow-block`, `flow-edge`): skips second AST projection
    /// (`FlatArena`), `NodeId -> FileColumns` position mapping, steps, and per-node membership.
    #[default]
    GraphOnly,
    /// Only node-positioned steps and memberships (`flow-step`, `flow-member`), keeping already
    /// populated blocks and edges intact.
    NodesOnly,
    /// Complete control-flow facts (`blocks`, `edges`, `steps`, and `members`).
    Full,
}

/// Borrowed source input, dialect, and requested granularity for `SyntaxOutboundPort::read_flow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FlowInput<'a> {
    /// Script already projected by the syntax pass.
    pub script: ScriptInput<'a>,
    /// Control-flow granularity to materialize.
    pub scope: FlowScope,
}

/// Reusable scratch buffers carried from file to file across walks so repeated files do not reallocate per-file tables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WalkBuffers {
    /// Lazily populated `oxc_semantic` binding facts and semantic early errors.
    pub semantics: SemanticFacts,
    /// Lazily populated control-flow facts.
    pub flow: FlowFacts,
    /// Lazily populated regular-expression carrier outcomes and synthetic pattern elements.
    pub patterns: PatternFacts,
    /// Decoded token spellings beside the numbered tree.
    pub decoded: TokenSpellings,
    /// Flat sibling piece-handle stack reused during numbered tree writing and projection sorting.
    pub sibling_pieces: Vec<SiblingHandle>,
    /// Open-node traversal stack reused across AST visits.
    pub open_nodes: Vec<SiblingHandle>,
    /// Flat sibling-kind stack reused during numbered tree writing.
    pub sibling_kinds: Vec<Kind>,
    /// Flat sibling-start stack reused during numbered tree writing.
    pub sibling_starts: Vec<Offset>,
    /// Flat sibling-end stack reused during numbered tree writing.
    pub sibling_ends: Vec<Offset>,
}

/// Storage shared by a file's initial parse and its subsequent lazy passes.
#[derive(Debug, Default)]
pub(crate) struct ParserScratch<P> {
    /// Syntax outputs and reusable sibling stacks.
    pub(crate) walk: WalkBuffers,
    /// Parser-specific storage also used for semantic analysis.
    pub(crate) projection: P,
}

/// Optional output destination for populating semantic facts during a flow pass.
#[derive(Debug)]
pub(crate) enum FlowSemanticsOutput<'a> {
    /// Populate binding facts and semantic early errors in the same pass.
    Collect(&'a mut SemanticFacts),
    /// Skip semantic fact population during the flow pass.
    Skip,
}

/// Optional precomputed semantic facts supplied to regex pattern parsing.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PatternSemantics<'a> {
    /// Precomputed semantic facts for the file.
    Present(&'a SemanticFacts),
    /// No precomputed semantic facts are available.
    Absent,
}
