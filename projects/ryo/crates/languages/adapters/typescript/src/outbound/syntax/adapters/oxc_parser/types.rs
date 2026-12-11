//! The compact flat projection arena while Oxc's typed visitor projects its nodes, with zero borrows on the parser allocator.

use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::types::{FlowWant, PatternWant, SiblingHandle};
use oxc_semantic::Scoping;
use oxc_span::Span;
use ryo_language::{Count, FloatBits, NameText, Offset, PropertyId};

/// Tagged handle pointing into `FlatArena::nodes` (high bit 0) or `FlatArena::leaves` (high bit 1), or `NO_INDEX` when absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PieceHandle(pub u32);

/// Index of one AST node inside `FlatArena::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NodeIndex(pub u32);

/// Index of one leaf inside `FlatArena::leaves`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LeafIndex(pub u32);

/// Index of one property entry inside `FlatArena::properties` (`NO_INDEX` when absent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PropIndex(pub u32);

/// Index of one decoded spelling slice inside `FlatArena::decoded_ranges` (`NO_INDEX` when spelling comes from source).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DecodedIndex(pub u32);

/// Oxc semantic `NodeId` index recorded for control-flow translation (`NO_INDEX` when absent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SemanticNodeIndex(pub u32);

/// Preorder position written for one Oxc semantic node (`NO_INDEX` when absent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WrittenNodePosition(pub u32);

/// Flat UTF-8 pool holding decoded token spellings, quoted pattern flags, and `BigInt` literals.
#[derive(Debug, Default)]
pub(super) struct TextPool(pub String);

/// Byte range inside `TextPool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TextRange(pub Span);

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
pub(super) struct ChildSpan {
    /// Standard kind of the piece.
    pub kind: Kind,
    /// Source byte range of the piece.
    pub span: Span,
}

/// Pairing of an AST node index with its pattern carrier index.
#[derive(Clone, Copy, Debug)]
pub(super) struct CarrierNode {
    /// AST node index inside `FlatArena::nodes`.
    pub node: NodeIndex,
    /// Index of its carrier inside `FlatArena::carriers`.
    pub carrier: CarrierIndex,
}

/// Initial capacity hints derived from the lexed file before projecting into `FlatArena`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArenaCapacity {
    /// Number of lexed tokens reported by `oxc_parser`.
    pub tokens: Count,
    /// Byte length of the readable UTF-8 source text.
    pub source_bytes: Count,
}

/// Control-flow graph draft paired with its per-semantic-node written tree position map.
#[derive(Debug, Default)]
pub(super) struct DraftedFlow {
    /// Drafted CFG blocks, edges, steps, and node block memberships.
    pub draft: FlowDraft,
    /// Written tree position for each Oxc semantic node.
    pub positions: NodePositions,
}

/// Completed owned projection returned after Oxc parser and semantic memory have been dropped.
#[derive(Debug)]
pub(super) struct BuiltProjection {
    /// Owned flat arena holding nodes, leaves, properties, pooled text, and carriers.
    pub arena: FlatArena,
    /// Root `Program` node index inside `arena`.
    pub root: NodeIndex,
    /// Optional drafted control-flow tables when `FlowWant::Needed`.
    pub flow: Option<DraftedFlow>,
}

/// One AST node in the flat projection arena, using intrusive singly-linked child and property lists.
#[derive(Clone, Copy, Debug)]
pub(super) struct FlatNode {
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
pub(super) struct FlatLeaf {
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
pub(super) enum PropValue {
    /// Static text value (flags, reference kind, numeric kind).
    Static(NameText<'static>),
    /// Byte offset formatted directly into `FileTreeWriter`.
    Offset(Offset),
    /// IEEE-754 binary64 bit pattern formatted directly when writing the tree.
    Float(FloatBits),
    /// Byte range inside `FlatArena::text_pool`.
    Pooled(TextRange),
}

/// One scalar property linked from a `FlatNode`.
#[derive(Clone, Copy, Debug)]
pub(super) struct FlatProp {
    /// The property identifier.
    pub id: PropertyId,
    /// Its owned value.
    pub value: PropValue,
    /// Next property index on the same node (`NO_INDEX` when last).
    pub next: PropIndex,
}

/// Temporary leaf record collected from `parsed.tokens`, hashbang, and comments before attaching into the tree.
#[derive(Clone, Copy, Debug)]
pub(super) struct RawLeaf {
    /// Its standard kind.
    pub kind: Kind,
    /// Source byte range.
    pub span: Span,
    /// Index into `FlatArena::decoded_ranges` (`NO_INDEX` when spelling comes from source).
    pub decoded: DecodedIndex,
}

/// Compact owned arena storing the projected tree so the parser allocator and semantic pass can drop before `FileTree` writing.
#[derive(Debug, Default)]
pub(super) struct FlatArena {
    /// All projected AST nodes, indexed by `NodeIndex`.
    pub nodes: Vec<FlatNode>,
    /// All attached token, comment, hashbang, and gap leaves.
    pub leaves: Vec<FlatLeaf>,
    /// Intrusively linked scalar properties attached to AST nodes.
    pub properties: Vec<FlatProp>,
    /// Flat UTF-8 pool holding decoded token spellings, quoted pattern flags, and `BigInt` literals.
    pub text_pool: TextPool,
    /// Byte slices into `text_pool`, indexed by `DecodedIndex`.
    pub decoded_ranges: Vec<TextRange>,
    /// Optional Oxc semantic `NodeId` index parallel to `nodes` (empty when `FlowWant::Omitted`).
    pub node_ids: Vec<SemanticNodeIndex>,
    /// Elements that may carry a regular-expression pattern (empty when `PatternWant::Omitted`).
    pub carriers: Vec<Carrier>,
    /// Strictly ascending `CarrierNode` pairs mapping AST nodes to their pattern carrier.
    pub carrier_nodes: Vec<CarrierNode>,
}

/// Borrowed reusable handle buffers lent from `WalkBuffers` during AST projection.
pub(super) struct ScratchHandles<'buf> {
    /// Stack of open AST nodes currently being visited.
    pub open: &'buf mut Vec<SiblingHandle>,
    /// Reusable buffer for sorting children during `attach` and tracking cursors during `attach_leaves`.
    pub sibling: &'buf mut Vec<SiblingHandle>,
}

/// A visitor's stack, lookup tables, and completed root nodes while walking the Oxc AST.
pub(super) struct VisitorStack<'buf> {
    /// Flat arena receiving projected nodes, properties, decoded strings, and carriers.
    pub arena: FlatArena,
    /// Stack of open AST nodes currently being visited, reused from `WalkBuffers`.
    pub open: &'buf mut Vec<SiblingHandle>,
    /// Completed root node index.
    pub root: Option<NodeIndex>,
    /// Parser-decoded values indexed by their exact source ranges.
    pub decoded: Vec<OxcDecoded>,
    /// Native node whose typed callback finishes its projection after the upstream walk.
    pub deferred: Option<VisitDepth>,
    /// Optional scoping from `oxc_semantic` (`None` on pure syntax walks).
    pub scoping: Option<Scoping>,
    /// The carriers a call noted whose string the walk has not reached yet, innermost last.
    pub pending: Vec<CarrierIndex>,
    /// Reusable scratch buffer for sorting a node's child list during `attach`.
    pub sort_scratch: &'buf mut Vec<SiblingHandle>,
    /// Whether to record semantic `NodeId` mappings for control flow.
    pub flow: FlowWant,
    /// Whether to record regular-expression carriers during the AST walk.
    pub patterns: PatternWant,
}

/// The decoded value at an exact parser source range, referencing `FlatArena::decoded_ranges`.
#[derive(Clone, Copy, Debug)]
pub(super) struct OxcDecoded {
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

/// Whether a node carries a regular-expression pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Carries {
    /// It carries none.
    Nothing,
    /// It carries the pattern of the carrier at this place of the walk's list.
    Pattern(CarrierIndex),
}

/// A place in the walk's list of carriers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CarrierIndex(pub usize);

/// Whether a `RegExp(...)` constructor call resolves to the global binding or a shadowed local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternOrigin {
    /// Unbound in file scope: refers to the global `RegExp` constructor.
    Global,
    /// Bound locally in file scope: checked only when refused.
    Local,
}

/// An element that may carry a regular-expression pattern: a pattern literal, or the string a call of `RegExp` takes first.
#[derive(Clone, Copy, Debug)]
pub(super) struct Carrier {
    /// The carrier's extent.
    pub span: Span,
    /// How the source writes the pattern.
    pub form: PatternForm,
    /// How the source writes the flags.
    pub flags: PatternFlags,
    /// Where the carrier was written in the element table.
    pub host: Hosting,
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
pub(super) enum PatternFlags {
    /// After the closing slash of a literal, at this extent.
    Bare(Span),
    /// As a string literal at this extent, with decoded text at `TextRange` in `FlatArena::text_pool`.
    Quoted(Span, TextRange),
    /// Not at all: the call takes no second argument.
    Absent,
    /// As an argument the source does not settle.
    Unknown,
}

/// Where a carrier stands in the element table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hosting {
    /// Not written: the projection dropped it.
    Unwritten,
    /// Written at this position.
    At(ryo_language::Position),
}

/// The graphs of a file's functions as the semantic pass built them, by the parser's node and block ids.
#[derive(Debug, Default)]
pub(super) struct FlowDraft {
    /// Every block's marks, by block id.
    pub cfg_blocks: Vec<ryo_language::FlowBlockFact>,
    /// Every edge, by block ids.
    pub cfg_edges: Vec<ryo_language::FlowEdgeFact>,
    /// Every step with a node: its block, place and kind, and the node's id.
    pub cfg_steps: Vec<DraftStep>,
    /// Every node's block, by node id.
    pub node_blocks: Vec<ryo_language::BlockNumber>,
}

/// A step with a node, by the node's id.
#[derive(Clone, Copy, Debug)]
pub(super) struct DraftStep {
    /// The step, its node not yet placed.
    pub step: ryo_language::FlowStepFact,
    /// The parser's id of its node.
    pub node: oxc_semantic::NodeId,
}

/// The written tree position (`WrittenNodePosition`, or `NO_INDEX` if absent) of each parser semantic node, indexed by `NodeId::index()`.
#[derive(Debug, Default)]
pub(super) struct NodePositions(pub Vec<WrittenNodePosition>);
