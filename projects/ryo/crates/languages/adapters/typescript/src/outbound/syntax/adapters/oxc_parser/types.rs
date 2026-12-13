//! The compact flat projection arena while Oxc's typed visitor projects its nodes, with zero borrows on the parser allocator.

use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::types::SiblingHandle;
use oxc_allocator::Allocator;
use oxc_span::Span;
use ryo_language::{Count, FloatBits, NameText, Offset, Position, PropertyId};

/// Whether `VisitorStack` records Oxc semantic `NodeId` mappings alongside projected nodes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TrackNodes {
    /// Do not record semantic `NodeId` mappings (pure syntax walk).
    #[default]
    No,
    /// Record semantic `NodeId` mappings for lazy CFG position translation.
    Yes,
}

/// Whether `VisitorStack` collects decoded token values and scalar node properties.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum CollectDecoded {
    /// Skip decoded token spellings and scalar properties (lazy CFG node mapping).
    #[default]
    No,
    /// Collect decoded token spellings and scalar properties (syntax walk).
    Yes,
}

/// Identifier start offset paired with its finalized `FileTree` position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IdentPlace {
    /// Source byte start offset of the identifier.
    pub start: Offset,
    /// Element position in `FileTree`.
    pub at: Position,
}

/// Tagged handle pointing into `FlatArena::nodes` (high bit 0) or `FlatArena::leaves` (high bit 1), or `NO_INDEX` when absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PieceHandle(pub u32);

/// Index of one AST node inside `FlatArena::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NodeIndex(pub u32);

/// Index of one leaf inside `FlatArena::leaves`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LeafIndex(pub u32);

/// Index of one property entry inside `FlatArena::properties` (`NO_INDEX` when absent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PropIndex(pub u32);

/// Index of one decoded spelling slice inside `FlatArena::decoded_ranges` (`NO_INDEX` when spelling comes from source).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecodedIndex(pub u32);

/// Oxc semantic `NodeId` index recorded for control-flow translation (`NO_INDEX` when absent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SemanticNodeIndex(pub u32);

/// Preorder position written for one Oxc semantic node (`NO_INDEX` when absent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WrittenNodePosition(pub u32);

/// Flat UTF-8 pool holding decoded token spellings, quoted pattern flags, and `BigInt` literals.
#[derive(Debug, Default)]
pub(crate) struct TextPool(pub String);

/// Byte range inside `TextPool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextRange(pub Span);

/// Decoded target of a non-absent `PieceHandle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PieceRef {
    /// Refers to an AST node in `FlatArena::nodes`.
    Node(NodeIndex),
    /// Refers to a leaf in `FlatArena::leaves`.
    Leaf(LeafIndex),
}

/// Whether a `JSXAttribute` node holds a matching `Literal` AST child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiteralMatch {
    /// No matching `Literal` child exists.
    Absent,
    /// A matching `Literal` child exists at the token's exact span.
    Present,
}

/// Head and tail handles of an intrusive linked list of child pieces.
#[derive(Clone, Copy, Debug)]
pub(super) struct ChildRange {
    /// First child in the list (`NO_INDEX` when empty).
    pub first: PieceHandle,
    /// Last child in the list (`NO_INDEX` when empty).
    pub last: PieceHandle,
}

/// Result of partitioning a parameter's children into decorator and non-decorator lists.
#[derive(Clone, Copy, Debug)]
pub(super) struct DecoratorSplit {
    /// Linked list of `Decorator` children.
    pub decorators: ChildRange,
    /// Linked list of all remaining children.
    pub others: ChildRange,
}

/// Standard kind and source span of one child piece.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChildSpan {
    /// Standard kind of the piece.
    pub kind: Kind,
    /// Source byte range of the piece.
    pub span: Span,
}

/// Initial capacity hints derived before projecting into `FlatArena`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArenaCapacity {
    /// Initial `FlatArena::nodes` capacity reservation.
    pub nodes: Count,
    /// Number of lexed tokens reported by `oxc_parser` (`0` when `CollectDecoded::No`).
    pub tokens: Count,
    /// Byte length of the readable UTF-8 source text (`0` when `CollectDecoded::No`).
    pub source_bytes: Count,
}

/// Reusable per-worker scratch buffers owned by `SyntaxOxcParserAdapter` across file walks.
#[derive(Default)]
pub(crate) struct OxcWalkScratch {
    /// Reusable Oxc AST bump allocator kept across normal files and released when oversized.
    pub allocator: Allocator,
    /// Flat projection arena reused across files.
    pub arena: FlatArena,
    /// Parser-decoded values reused across files.
    pub decoded: Vec<OxcDecoded>,
    /// Temporary leaf records reused across files.
    pub raw_leaves: Vec<RawLeaf>,
    /// Stably sorted identifier table reused during lazy `oxc_semantic` mapping.
    pub sorted_idents: Vec<IdentPlace>,
    /// Open-node stack reused during lazy CFG position translation.
    pub flow_open: Vec<SiblingHandle>,
    /// Sibling sort stack reused during lazy CFG position translation.
    pub flow_sibling: Vec<SiblingHandle>,
    /// Draft CFG and semantic records reused across lazy `oxc_semantic` passes.
    pub flow_draft: FlowDraft,
    /// Semantic `NodeId -> FileTree Position` table reused across lazy CFG passes.
    pub flow_positions: NodePositions,
}

impl core::fmt::Debug for OxcWalkScratch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(OxcWalkScratch))
            .field(
                super::constants::DEBUG_FIELD_ALLOCATOR_CAPACITY,
                &self.allocator.capacity(),
            )
            .field(super::constants::DEBUG_FIELD_ARENA, &self.arena)
            .finish_non_exhaustive()
    }
}

/// One AST node in the flat projection arena, using intrusive singly-linked child and property lists.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatNode {
    /// Its standard kind (`Kind::Node(_)` or `Kind::Extra(Extra::Error)` for transparent wrappers).
    pub kind: Kind,
    /// Source byte range.
    pub span: Span,
    /// First child piece handle (`NO_INDEX` when childless).
    pub first_child: PieceHandle,
    /// Last child piece handle (`NO_INDEX` when childless).
    pub last_child: PieceHandle,
    /// Next sibling piece handle in its parent's child list (`NO_INDEX` when last).
    pub next_sibling: PieceHandle,
    /// Head index into `FlatArena::properties` (`NO_INDEX` when the node has no properties).
    pub first_prop: PropIndex,
}

/// One token, comment, hashbang, or whitespace/error gap in the flat projection arena.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatLeaf {
    /// Its standard kind (`Kind::Token(_)` or `Kind::Extra(_)`).
    pub kind: Kind,
    /// Source byte range.
    pub span: Span,
    /// Index into `FlatArena::decoded_ranges` (`NO_INDEX` when spelling comes straight from source).
    pub decoded: DecodedIndex,
    /// Next sibling piece handle in its parent's child list (`NO_INDEX` when last).
    pub next_sibling: PieceHandle,
}

/// Owned scalar property value stored in `FlatArena::properties` without borrowing the parser arena.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PropValue {
    /// Static text value (flags, numeric kind).
    Static(NameText<'static>),
    /// IEEE-754 binary64 bit pattern formatted directly when writing the tree.
    Float(FloatBits),
    /// Byte range inside `FlatArena::text_pool`.
    Pooled(TextRange),
}

/// One scalar property linked from a `FlatNode`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatProp {
    /// The property identifier.
    pub id: PropertyId,
    /// Its owned value.
    pub value: PropValue,
    /// Next property index on the same node (`NO_INDEX` when last).
    pub next: PropIndex,
}

/// Temporary leaf record collected from `parsed.tokens`, hashbang, and comments before attaching into the tree.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawLeaf {
    /// Its standard kind.
    pub kind: Kind,
    /// Source byte range.
    pub span: Span,
    /// Index into `FlatArena::decoded_ranges` (`NO_INDEX` when spelling comes from source).
    pub decoded: DecodedIndex,
}

/// Compact owned arena storing the projected tree so the parser allocator can drop before `FileTree` writing.
#[derive(Debug, Default)]
pub(crate) struct FlatArena {
    /// All projected AST nodes, indexed by `NodeIndex`.
    pub nodes: Vec<FlatNode>,
    /// All attached token, comment, hashbang, and gap leaves.
    pub leaves: Vec<FlatLeaf>,
    /// Intrusively linked scalar properties attached to AST nodes.
    pub properties: Vec<FlatProp>,
    /// Flat UTF-8 pool holding decoded token spellings and `BigInt` literals.
    pub text_pool: TextPool,
    /// Byte slices into `text_pool`, indexed by `DecodedIndex`.
    pub decoded_ranges: Vec<TextRange>,
    /// Optional Oxc semantic `NodeId` index parallel to `nodes` (empty when `TrackNodes::No`).
    pub node_ids: Vec<SemanticNodeIndex>,
}

/// Borrowed reusable handle buffers lent from `WalkBuffers` during AST projection.
pub(crate) struct ScratchHandles<'buf> {
    /// Stack of open AST nodes currently being visited.
    pub open: &'buf mut Vec<SiblingHandle>,
    /// Reusable buffer for sorting children during `attach` and tracking cursors during `attach_leaves`.
    pub sibling: &'buf mut Vec<SiblingHandle>,
}

/// A visitor's stack, lookup tables, and completed root nodes while walking the Oxc AST.
pub(super) struct VisitorStack<'buf> {
    /// Flat arena receiving projected nodes, properties, and decoded strings.
    pub arena: &'buf mut FlatArena,
    /// Stack of open AST nodes currently being visited, reused from `WalkBuffers`.
    pub open: &'buf mut Vec<SiblingHandle>,
    /// Completed root node index.
    pub root: Option<NodeIndex>,
    /// Parser-decoded values indexed by their exact source ranges.
    pub decoded: &'buf mut Vec<OxcDecoded>,
    /// Native node whose typed callback finishes its projection after the upstream walk.
    pub deferred: Option<VisitDepth>,
    /// Reusable scratch buffer for sorting a node's child list during `attach`.
    pub sort_scratch: &'buf mut Vec<SiblingHandle>,
    /// Whether to record semantic `NodeId` mappings for lazy CFG projection.
    pub track_nodes: TrackNodes,
    /// Whether to collect decoded token values (`Yes` for syntax walk, `No` for CFG mapping).
    pub collect_decoded: CollectDecoded,
}

/// The decoded value at an exact parser source range, referencing `FlatArena::decoded_ranges`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OxcDecoded {
    /// Source byte range.
    pub span: Span,
    /// Index into `FlatArena::decoded_ranges`.
    pub range: DecodedIndex,
    /// The token kind in the standard's names.
    pub token_kind: Token,
}

/// Stack depth before entering a node with a typed normalization callback.
#[derive(Clone, Copy, Debug)]
pub(super) struct VisitDepth(pub usize);

/// Whether a `RegExp(...)` constructor call resolves to the global binding or a shadowed local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternOrigin {
    /// Unbound in file scope: refers to the global `RegExp` constructor.
    Global,
    /// Bound locally in file scope: checked only when refused.
    Local,
}

/// An element that may carry a regular-expression pattern: a pattern literal, or the string a call of `RegExp` takes first.
#[derive(Clone, Debug)]
pub(super) struct Carrier<'a> {
    /// The carrier's position in `FileTree`.
    pub host: Position,
    /// The carrier's extent.
    pub span: Span,
    /// How the source writes the pattern.
    pub form: PatternForm,
    /// How the source writes the flags.
    pub flags: PatternFlags<'a>,
}

/// How the source writes a pattern.
#[derive(Clone, Copy, Debug)]
pub(super) enum PatternForm {
    /// Between the slashes of a pattern literal, at this extent.
    Literal(Span),
    /// As a string literal, the first argument of a call of `RegExp` with resolved global/local origin.
    Constructor(PatternOrigin),
    /// Not at all: the first argument of a call of `RegExp` is no string, and the carrier is the string its second argument is.
    Flags,
}

/// How far a carrier is read: a pattern the global constructor or a literal reads is written whole; any other is only checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternReach {
    /// Written whole: the flags, then the pattern's elements or the place and message of what the library refused.
    Read,
    /// Written only when the library refuses it: the flags, and the place and message of what it refused; never any element.
    Checked,
}

/// How the source writes the flags of a pattern.
#[derive(Clone, Copy, Debug)]
pub(super) enum PatternFlags<'a> {
    /// After the closing slash of a literal, at this extent.
    Bare(Span),
    /// As a string literal at this extent, with decoded text borrowed from `TokenSpellings`.
    Quoted(Span, NameText<'a>),
    /// Not at all: the call takes no second argument.
    Absent,
    /// As an argument the source does not settle.
    Unknown,
}

/// Draft identifier reference keyed by parser `NodeId` prior to `FileTree` position translation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DraftReference {
    /// Parser semantic node id of the `IdentifierReference`.
    pub node: oxc_semantic::NodeId,
    /// Declaration start offset resolved by `oxc_semantic::Scoping`, if bound.
    pub declaration: Option<Offset>,
    /// Reference read/write/type flags spelling.
    pub flags: NameText<'static>,
}

/// Draft binding redeclaration keyed by parser `NodeId` prior to `FileTree` position translation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DraftRedeclaration {
    /// Parser semantic node id of the redeclaring `BindingIdentifier`.
    pub node: oxc_semantic::NodeId,
    /// Byte start offset of the symbol's first declaration.
    pub first: Offset,
}

/// Node-keyed control-flow and semantic drafts awaiting `NodeId -> FileTree Position` translation.
#[derive(Debug, Default)]
pub(crate) struct FlowDraft {
    /// Every step with a node: its block, place and kind, and the node's id.
    pub cfg_steps: Vec<DraftStep>,
    /// Every node's block, by node id.
    pub node_blocks: Vec<ryo_language::BlockNumber>,
    /// Draft semantic references when piggybacking semantics alongside node-positioned CFG.
    pub references: Vec<DraftReference>,
    /// Draft semantic redeclarations when piggybacking semantics alongside node-positioned CFG.
    pub redeclarations: Vec<DraftRedeclaration>,
}

/// A step with a node, by the node's id.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DraftStep {
    /// The step, its node not yet placed.
    pub step: ryo_language::FlowStepFact,
    /// The parser's id of its node.
    pub node: oxc_semantic::NodeId,
}

/// The written tree position (`WrittenNodePosition`, or `NO_INDEX` if absent) of each parser semantic node, indexed by `NodeId::index()`.
#[derive(Debug, Default)]
pub(crate) struct NodePositions(pub Vec<WrittenNodePosition>);

/// Independently selected passes for the eager syntax walk and lazy analyses.
#[derive(Debug)]
pub(crate) struct ParserPasses<A, F, P, L, S, W> {
    /// The arena pass.
    pub(crate) arena: A,
    /// The flow pass.
    pub(crate) flow: F,
    /// The patterns pass.
    pub(crate) patterns: P,
    /// The projection pass.
    pub(crate) projection: L,
    /// The semantics pass.
    pub(crate) semantics: S,
    /// The writer pass.
    pub(crate) writer: W,
}

/// Whether the requested flow facts could be projected onto the existing syntax tree.
#[derive(Debug)]
pub(crate) enum FlowProjection {
    /// The requested graph or node facts are available.
    Complete,
    /// Mismatched trees. Retain independently recovered semantic facts only.
    Recovered {
        /// Number of nodes encountered in the lazy pass.
        walked: Count,
        /// Number of nodes in the original walk.
        expected: Count,
    },
}

/// Earlier siblings come first, followed by shorter spans at the same start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct OxcSiblingOrder {
    /// First source byte.
    pub start: Offset,
    /// Prefer an enclosing sibling when starts coincide.
    pub end: std::cmp::Reverse<Offset>,
}
