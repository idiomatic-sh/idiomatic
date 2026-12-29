//! Plain data types for the zero-shadow-tree Oxc syntax-tree adapter.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use core::hash::{Hash, Hasher};
use oxc_allocator::{Address, Allocator, GetAddress as _};
use oxc_ast::ast::{
    AssignmentTargetPropertyIdentifier, CatchParameter, FormalParameter, FormalParameterRest,
    VariableDeclarator,
};
use oxc_ast::{AstKind, AstType};
use oxc_cfg::BlockNodeId;
use oxc_parser::ParserReturn;
use oxc_regular_expression::Options;
use oxc_semantic::{Semantic, SymbolId};
use oxc_span::Span;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, CharacterEscape, FlowEdge, FlowRegion, PatternClass, PatternReference,
    PatternSequence, PatternStatus,
};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeInterest, SiblingEdges};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, Offset, PointName};
use strum::EnumCount as _;

/// Reusable non-`'ast` worker-local buffers retained and capped across files.
pub(crate) struct OxcTreeScratch {
    /// Bounded reusable UTF-8 scratch buffer for `QualifiedName`, `StaticName`, and `BindingTarget`.
    pub text_scratch: String,
    /// Memoized per-symbol read/write totals for the active `Scoping`.
    pub access_counts: AccessCounts,
    /// Sorted non-empty child byte ranges for `push_node_tokens`.
    pub child_spans: Vec<OxcSpanBounds>,
    /// Contextual lexical refinement ranges for `push_node_tokens`.
    pub contexts: Vec<ContextRange>,
    /// Comment and hashbang trivia buffer for `push_node_tokens`.
    pub trivia: Vec<TriviaEntry>,
    /// Memoized `ExpressionPure` verdicts keyed by arena address.
    pub pure_cache: FxHashMap<Address, OxcExpressionEffect>,
    /// Per-node parsed regular-expression cache keyed by `(AstType, Address)`.
    pub regex_cache: FxHashMap<NodeKey, CachedPattern>,
    /// Per-region lazy projected `FlowRegion` cache keyed by entry `NodeIdx`.
    pub flow_regions: FxHashMap<NodeIdx, FlowRegion>,
}

/// Reusable per-worker Oxc parser arena and scratch buffers capped across files.
pub(crate) struct OxcTreeStorage {
    /// Arena reset and capped after every file parse.
    pub allocator: Allocator,
    /// Worker-local non-`'ast` buffers reused across files.
    pub scratch: OxcTreeScratch,
}

/// Borrowed UTF-8 source text slice.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SourceText<'a>(pub &'a str);

/// Owned UTF-8 regular-expression flags text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OwnedFlags(pub String);

/// Dense index into `ImportTable::modules` for O(1) shared module-specifier lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ModuleSpecId(pub u32);

/// Shared-prefix ES import table (`O(K + L)` memory, pure AST, zero `oxc_semantic` dependency).
pub(super) struct ImportTable<'ast> {
    /// Deduplicated module specifier slices borrowed directly from the Oxc arena.
    pub modules: Vec<&'ast str>,
    /// Flat pool of import specifier entries.
    pub entries: Vec<super::passes::imports::ImportTarget<'ast>>,
    /// Head entry index in `entries` keyed by local identifier name.
    pub by_name: FxHashMap<&'ast str, u32>,
}

/// Precomputed `OperatorTag` storage (`u16::MAX` = `Absent`, else `KindBits(raw)`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TagBits(pub u16);

/// Number of alias hops traversed along an immutable binding chain.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct HopDepth(pub i64);

/// Cached per-symbol read/write access total (`-1` = uncomputed).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct AccessCount(pub i64);

/// One 64-bit Merkle hash lane for `ExpressionKey`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct HashLane(pub u64);

/// One byte mixed into the `ExpressionKey` hash.
#[derive(Clone, Copy)]
pub(super) struct HashByte(pub u8);

/// One 64-bit word mixed into the `ExpressionKey` hash.
#[derive(Clone, Copy)]
pub(super) struct HashWord(pub u64);

/// Fixed 22-byte inline UTF-8 base64url digest for `ExpressionKey`.
#[derive(Clone, Copy)]
pub(super) struct InlineDigest(pub [u8; 22]);

/// Dense `NodeId::index()` key for per-region flow caches.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct NodeIdx(pub usize);

/// Native Oxc CFG `BlockNodeId::index()`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct BlockIdx(pub usize);

/// Compact region-local CFG block index.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct LocalBlockIdx(pub usize);

/// Byte position inside the source file.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BytePos(pub u32);

/// Half-open byte span `[start, end)` inside the source file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct OxcSpanBounds {
    /// Inclusive start byte offset.
    pub start: BytePos,
    /// Exclusive end byte offset.
    pub end: BytePos,
}

/// Priority rank for contextual token overrides on identical spans.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ContextRank(pub u8);

/// One Unicode scalar value classified by the lexical gap scanner.
#[derive(Clone, Copy)]
pub(super) struct GapChar(pub char);

/// One hashbang or comment trivia slice inside a node's span.
#[derive(Clone, Copy)]
pub(super) struct TriviaEntry {
    /// Byte span in the source file.
    pub span: Span,
    /// Emitted grammar kind.
    pub kind: Kind,
}

/// One scanned lexical token or whitespace gap.
#[derive(Clone, Copy)]
pub(super) struct GapToken {
    /// Byte span in the source file.
    pub span: Span,
    /// Scanned raw grammar kind.
    pub kind: Kind,
}

/// Byte window where a direct operator token may appear for a node.
#[derive(Clone, Copy)]
pub(super) enum OperatorWindow {
    /// Operator token must fall within `bounds`.
    Bounded(OxcSpanBounds),
    /// Node does not own a direct operator token.
    Absent,
}

/// Whether the direct operator field has already been assigned for the current node.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OperatorEmitted {
    /// No operator token emitted yet.
    Pending,
    /// Direct operator token already emitted.
    Emitted,
}

/// Whether an `AstKind` emits an `ESTree` node or is a transparent Oxc wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeForm {
    /// Emitted `ESTree` node kind.
    Emit(Node),
    /// Transparent wrapper omitted from `ESTree`.
    Transparent,
}

/// Zero-copy borrowed handle kind into an Oxc AST arena.
#[derive(Clone, Copy)]
pub(super) enum OxcKind<'ast> {
    /// Native Oxc AST node directly in the parser arena.
    Native(AstKind<'ast>),
    /// Synthetic `ESTree` `TSParameterProperty` wrapping a decorated/modifier parameter.
    ParameterProperty(&'ast FormalParameter<'ast>),
    /// Synthetic `ESTree` `AssignmentPattern` wrapping a parameter with a default initializer.
    ParameterDefault(&'ast FormalParameter<'ast>),
    /// Synthetic `ESTree` `AssignmentPattern` for destructured shorthand `({ x = init } = obj)`.
    AssignTargetDefault(&'ast AssignmentTargetPropertyIdentifier<'ast>),
    /// `ESTree` formal parameter binding carrying decorators and/or a type annotation.
    AnnotatedParam(&'ast FormalParameter<'ast>),
    /// `ESTree` formal parameter binding carrying a type annotation (decorators on wrapper).
    AnnotatedParamBare(&'ast FormalParameter<'ast>),
    /// `ESTree` rest parameter binding carrying decorators and/or a type annotation.
    AnnotatedRest(&'ast FormalParameterRest<'ast>),
    /// `ESTree` catch parameter binding carrying a type annotation.
    AnnotatedCatch(&'ast CatchParameter<'ast>),
    /// `ESTree` variable declarator binding carrying a type annotation.
    AnnotatedVarDecl(&'ast VariableDeclarator<'ast>),
    /// Synthetic `ESTree` `Identifier` (`import`/`meta`, `new`/`target`, or `global`).
    SyntheticIdentifier(Span),
}

impl PartialEq for OxcKind<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Native(left), Self::Native(right)) => {
                left.ty() == right.ty() && left.address() == right.address()
            }
            (Self::ParameterProperty(left), Self::ParameterProperty(right))
            | (Self::ParameterDefault(left), Self::ParameterDefault(right))
            | (Self::AnnotatedParam(left), Self::AnnotatedParam(right))
            | (Self::AnnotatedParamBare(left), Self::AnnotatedParamBare(right)) => {
                left.span == right.span
            }
            (Self::AssignTargetDefault(left), Self::AssignTargetDefault(right)) => {
                left.span == right.span
            }
            (Self::AnnotatedRest(left), Self::AnnotatedRest(right)) => left.span == right.span,
            (Self::AnnotatedCatch(left), Self::AnnotatedCatch(right)) => left.span == right.span,
            (Self::AnnotatedVarDecl(left), Self::AnnotatedVarDecl(right)) => {
                left.span == right.span
            }
            (Self::SyntheticIdentifier(left), Self::SyntheticIdentifier(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for OxcKind<'_> {}

/// Whether `OxcNode::span` and `OxcNode::tag_raw` are materialized or deferred on demand.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DeferredFacts {
    /// `span` and `tag_raw` are already populated on this handle.
    Materialized,
    /// `span` and `tag_raw` were deferred for `AncestorsOnly`/`DescendOnly` traversal.
    Deferred,
}

/// Copyable zero-shadow-tree node handle handed to `DirectWalkService`.
#[derive(Clone, Copy)]
pub(super) struct OxcNode<'ast> {
    /// Borrowed native or synthetic `ESTree` payload.
    pub kind: OxcKind<'ast>,
    /// `ESTree` byte span in the source file.
    pub span: ByteSpan,
    /// `ESTree` node kind emitted for this handle.
    pub node: Node,
    /// `ESTree` field role assigned by the parent.
    pub field: FieldCode,
    /// Precomputed `OperatorTag` (`TagBits(u16::MAX)` = `Absent`, else `KindBits(raw)`).
    pub tag_raw: TagBits,
    /// Parent-inherited lexical context override (`JsxName`, `JsxString`, `ImportOptions`).
    pub context: LexicalContext,
    /// `Flag::Raised` when this handle is guaranteed to have zero direct child productions.
    pub leaf: Flag,
    /// Sibling boundary edges within its parent's direct child list (hint, excluded from equality).
    pub sib_edges: SiblingEdges,
    /// Whether `span` and `tag_raw` are materialized or deferred on demand.
    pub facts_state: DeferredFacts,
}

impl PartialEq for OxcNode<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node
            && self.field == other.field
            && self.context == other.context
            && self.leaf == other.leaf
            && self.kind == other.kind
            && (self.facts_state == DeferredFacts::Deferred
                || other.facts_state == DeferredFacts::Deferred
                || (self.span == other.span && self.tag_raw == other.tag_raw))
    }
}

impl Eq for OxcNode<'_> {}
impl Hash for OxcNode<'_> {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        // Span and tag can be deferred. Only the underlying syntax identity
        // and field remain invariant when materializing an existing handle.
        self.field.hash(state);
        core::mem::discriminant(&self.kind).hash(state);
        match self.kind {
            OxcKind::Native(node) => node.address().hash(state),
            OxcKind::ParameterProperty(node)
            | OxcKind::ParameterDefault(node)
            | OxcKind::AnnotatedParam(node)
            | OxcKind::AnnotatedParamBare(node) => node.span.hash(state),
            OxcKind::AssignTargetDefault(node) => node.span.hash(state),
            OxcKind::AnnotatedRest(node) => node.span.hash(state),
            OxcKind::AnnotatedCatch(node) => node.span.hash(state),
            OxcKind::AnnotatedVarDecl(node) => node.span.hash(state),
            OxcKind::SyntheticIdentifier(span) => span.hash(state),
        }
    }
}

/// Borrowed inputs used to construct a live read-only `OxcTreeReader`.
pub(super) struct OxcTreeInput<'ast, I, D> {
    /// Parsed Oxc program and optional tokens.
    pub parsed: &'ast ParserReturn<'ast>,
    /// Live Oxc arena (used for regex ASTs when queried).
    pub arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    pub source: SourceText<'ast>,
    /// Source byte length.
    pub source_len: Offset,
    /// Sound absent-node bitmask fused into `early_syntax::collect`.
    pub absent_nodes: KindMask,
    /// Disjoint recorder.
    pub instruments: &'ast I,
    /// Numeric literal exactness decoder.
    pub decoder: &'ast D,
    /// Worker-local reusable non-`'ast` scratch buffers lent for this file walk.
    pub scratch: &'ast mut OxcTreeScratch,
}

/// Disjoint measurement points owned by the Oxc tree adapter.
pub(super) enum OxcTreePoint {
    /// Per-worker storage allocation.
    Storage,
    /// File path dialect resolution.
    Dialect,
    /// Source parsing into the reusable Oxc arena.
    Parse,
    /// Lazy `Scoping`-only semantic construction on first binding/edge query without CFG demand.
    Semantic,
    /// Lazy raw comment table projection when queried.
    Comments,
    /// Lazy full semantic and control-flow graph construction when queried by surviving candidates.
    Cfg,
    /// Lazy `FileFlow` graph projection when queried.
    Flow,
}

impl From<OxcTreePoint> for PointName {
    fn from(point: OxcTreePoint) -> Self {
        match point {
            OxcTreePoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            OxcTreePoint::Dialect => {
                concat!(module_path!(), stringify!(.), stringify!(dialect)).into()
            }
            OxcTreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            OxcTreePoint::Semantic => {
                concat!(module_path!(), stringify!(.), stringify!(semantic)).into()
            }
            OxcTreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            OxcTreePoint::Cfg => concat!(module_path!(), stringify!(.), stringify!(cfg)).into(),
            OxcTreePoint::Flow => concat!(module_path!(), stringify!(.), stringify!(flow)).into(),
        }
    }
}

/// Pre-classified numeric literal exactness check awaiting decoder verification.
pub(super) enum NumericExactSpec<'a> {
    /// Node is not a numeric literal.
    Absent,
    /// Short integer literal guaranteed exact in IEEE-754 f64.
    Exact,
    /// Raw literal slice and bit representation to verify through `DecodedServicePort`.
    Check(SourceText<'a>, FloatBits),
}

/// Composite lookup key for Oxc's arena-allocated AST nodes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct NodeKey {
    /// Discriminant of the AST node.
    pub ty: AstType,
    /// Arena pointer address of the AST node.
    pub addr: Address,
}

/// Result of projecting an `OxcKind` to its underlying native `AstKind`.
#[derive(Clone, Copy)]
pub(super) enum NativeLookup<'ast> {
    /// Backed by a native Oxc AST node.
    Native(AstKind<'ast>),
    /// Purely synthetic `ESTree` node with no native Oxc node.
    Synthetic,
}

/// Resolved target of an immutable variable initializer chain.
#[derive(Clone, Copy)]
pub(super) struct OxcResolvedTarget<'ast> {
    /// Final target AST node reached by following immutable bindings.
    pub target: AstKind<'ast>,
    /// Number of hops traversed along the chain.
    pub depth: HopDepth,
}

/// Resolved symbol presence for a reference or declaration identifier.
#[derive(Clone, Copy)]
pub(super) enum SymbolLookup {
    /// Resolved to a declared symbol in the file.
    Bound(SymbolId),
    /// Reference has no local declaration.
    Unbound,
}

/// Resolved symbol and access classification for a binding query.
#[derive(Clone, Copy)]
pub(super) struct SymbolAccess {
    /// Symbol target if bound.
    pub symbol: SymbolLookup,
    /// Read/write/declaration access kind.
    pub access: BindingAccess,
}

/// Per-symbol read/write access totals indexed densely by `SymbolId::index()`.
pub(super) struct AccessCounts {
    /// Read + type reference counts per symbol (`AccessCount(-1)` = uncomputed).
    pub reads: Vec<AccessCount>,
    /// Write reference counts per symbol (`AccessCount(-1)` = uncomputed).
    pub writes: Vec<AccessCount>,
}

/// Lazily constructed Oxc semantic model with cached lookup tables.
pub(super) struct LazySemantic<'ast> {
    /// Live Oxc semantic tables built over `program`.
    pub semantic: Semantic<'ast>,
}

/// Contextual lexical refinement categories for Oxc tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexicalContext {
    /// Ordinary token with no contextual override.
    Normal,
    /// JSX element or attribute identifier.
    JsxName,
    /// JSX attribute string literal.
    JsxString,
    /// Import attribute clause (`with` / `assert`).
    ImportOptions,
    /// Property or label identifier where keywords/booleans/null act as identifiers.
    Identifier,
    /// Shorthand semantic alias sharing its byte span with a physical token owner (emits zero tokens).
    Alias,
}

/// Parent-level lexical context propagation rule applied inline to emitted children.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ParentContext {
    /// No parent-driven context override.
    Normal,
    /// Direct child of `JSXAttribute`.
    JsxAttribute,
    /// Direct child of `TSImportType`.
    TsImportType,
    /// Direct child inside an import options object.
    ImportOptions,
    /// Direct shorthand alias child sharing its byte span with a sibling token owner.
    ForceAlias,
}

/// Span annotated with its lexical token context.
#[derive(Clone, Copy)]
pub(super) struct ContextRange {
    /// Covered byte span in the source file.
    pub span: Span,
    /// Contextual token refinement rule.
    pub context: LexicalContext,
}

/// Reusable scratch buffers shared across `push_node_tokens` calls on one parsed file.
pub(super) struct TokenScratch<'ast> {
    /// Direct child nodes populated by the single authoritative `children::push_children`.
    pub child_nodes: Vec<OxcNode<'ast>>,
    /// Sorted non-empty child byte ranges derived from `child_nodes` (worker-local).
    pub child_spans: &'ast mut Vec<OxcSpanBounds>,
    /// Reusable contextual refinement buffer (worker-local).
    pub contexts: &'ast mut Vec<ContextRange>,
    /// Reusable comment/hashbang trivia buffer (worker-local).
    pub trivia: &'ast mut Vec<TriviaEntry>,
}

/// Evaluation effect classification for `ExpressionPure`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OxcExpressionEffect {
    /// Evaluation has no observable side effects.
    Pure,
    /// Evaluation can trigger observable side effects.
    Observable,
}

/// Zero-alloc 128-bit Merkle structural hash state for `ExpressionKey`.
pub(super) struct ExprShapeState<'a> {
    /// Source file text.
    pub source: SourceText<'a>,
    /// First 64-bit independent Merkle hash lane.
    pub h0: HashLane,
    /// Second 64-bit independent Merkle hash lane.
    pub h1: HashLane,
}

impl<'a> From<SourceText<'a>> for ExprShapeState<'a> {
    fn from(source: SourceText<'a>) -> Self {
        Self {
            source,
            h0: HashLane(0xcbf2_9ce4_8422_2325),
            h1: HashLane(0x9e37_79b9_7f4a_7c15),
        }
    }
}

/// Regular-expression carrier form before pattern parsing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OxcPatternCarrier<'a> {
    /// Regex literal `/body/flags`.
    Literal,
    /// `RegExp(body)` without explicit flags.
    Constructor,
    /// `RegExp(body, flags)` with raw source flags text.
    WithFlags(SourceText<'a>),
}

/// Whether a regex constructor body is statically known.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OxcPatternBody {
    /// Body text is statically known.
    Static,
    /// Body expression is dynamic.
    Dynamic,
}

/// Prepared regex carrier input for `oxc_regular_expression`.
pub(super) struct OxcPatternInput<'a> {
    /// Pattern body text.
    pub body: SourceText<'a>,
    /// Decoded flags text.
    pub flags: SourceText<'a>,
    /// Carrier form.
    pub carrier: OxcPatternCarrier<'a>,
    /// Static vs dynamic body marker.
    pub body_kind: OxcPatternBody,
    /// Span offset options for `oxc_regular_expression`.
    pub options: Options,
}

/// Compact `Copy` cached regex item paired with its carrier-relative span.
#[derive(Clone, Copy)]
pub(super) struct CachedItem<K> {
    /// Span relative to the owning regex carrier.
    pub span: ByteSpan,
    /// Copy semantic key projected into `SyntaxItemKey` on demand.
    pub key: K,
}

/// Cached regex parse outcome per carrier node.
pub(super) struct CachedPattern {
    /// Static vs dynamic body marker so dynamic bodies never fabricate `PatternStatus::Valid`.
    pub body_kind: OxcPatternBody,
    /// Parsed pattern validity status.
    pub status: PatternStatus,
    /// Decoded flags text.
    pub flags: OwnedFlags,
    /// Parsed character items.
    pub characters: Box<[CachedItem<(CharacterEscape, u32)>]>,
    /// Parsed character-class items.
    pub classes: Box<[CachedItem<PatternClass>]>,
    /// Parsed backreference items.
    pub references: Box<[CachedItem<PatternReference>]>,
    /// Parsed character-sequence items.
    pub sequences: Box<[CachedItem<PatternSequence>]>,
    /// Parse error issue items.
    pub issues: Box<[CachedItem<PatternStatus>]>,
}

/// Control-flow transfer represented by a cloned `try ... finally` CFG region.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum CleanupTransfer {
    /// Bare `return;` transfer through `finally`.
    ReturnEmpty,
    /// Valued `return expr;` transfer through `finally`.
    ReturnValue,
    /// `break`/`continue` jump transfer through `finally` targeting `Count`.
    Jump(Count),
    /// Explicit catch-handled exception transfer through `finally`.
    CaughtThrow,
    /// Uncaught throw transfer through `finally`.
    UncaughtThrow,
    /// Interrupted fallthrough exception transfer through `finally`.
    Interrupted,
}

/// Map key for cloned `finally` regions.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CopyKey {
    /// Control-flow transfer for the cloned region.
    pub transfer: CleanupTransfer,
    /// Entry block of the original `finally` body.
    pub body: BlockNodeId,
}

/// Optional `finally` cleanup body entry block.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CleanupTarget {
    /// Block is protected by a `finally` cleanup body starting here.
    Present(BlockNodeId),
    /// Block has no enclosing `finally` cleanup body.
    Absent,
}

/// Outgoing CFG edge buffer wrapper avoiding bare tuple parameters.
pub(super) struct FlowEdges(pub Vec<(FlowEdge, Count)>);

/// Precomputed per-`Node` interest table for zero-overhead preorder pruning.
#[derive(Clone, Copy)]
pub(super) struct InterestTable(pub [NodeInterest; Node::COUNT]);

/// Optional per-`Node` interest filter used by `ChildCollector`.
#[derive(Clone, Copy)]
pub(super) enum InterestFilter<'a> {
    /// Emit every child matching the field filter.
    All,
    /// Prune `SkipSubtree` nodes and non-`Visit` leaves using `table`.
    Table(&'a InterestTable),
}

/// Field selection filter applied while enumerating `ESTree` children.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldFilter {
    /// Emit children across every field.
    All,
    /// Emit only children occupying the specified field.
    Only(FieldCode),
}

/// Zero-overhead plain data output buffer for child enumeration.
pub(super) struct ChildCollector<'a, S> {
    /// Destination child sink (vector or direct preorder walker).
    pub out: &'a mut S,
    /// Optional preorder interest pruning table.
    pub interest: InterestFilter<'a>,
    /// Field selection filter for emitted children.
    pub wanted: FieldFilter,
    /// Parent lexical context propagated inline to emitted children.
    pub parent_ctx: ParentContext,
    /// Active sibling boundary edges assigned to emitted children.
    pub sib_edges: SiblingEdges,
}

/// Optional `OxcKind` override for annotated bindings.
#[derive(Clone, Copy)]
pub(super) enum OptionalKind<'ast> {
    /// Annotated wrapper kind is present.
    Present(OxcKind<'ast>),
    /// Use the unwrapped native binding kind.
    Absent,
}

/// Optional `OxcNode` construction result.
#[derive(Clone, Copy)]
pub(super) enum OptionalNode<'ast> {
    /// Concrete emitted `ESTree` node.
    Present(OxcNode<'ast>),
    /// Transparent or omitted node.
    Absent,
}

/// Whether another sibling precedes a list slice in the parent's child order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PrevSibling {
    /// First list in the parent's child order.
    None,
    /// At least one child precedes this list.
    Present,
}

/// Whether parameter decorators belong directly on the parameter binding or an outer wrapper.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DecoratorPlacement {
    /// Parameter carries its own decorators.
    Inline,
    /// Outer `TSParameterProperty` owns the decorators.
    OnWrapper,
}

/// Synthetic `MetaProperty` pair selector.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MetaKind {
    /// `import.meta`.
    ImportMeta,
    /// `new.target`.
    NewTarget,
}

/// List element index within a parent's sibling slice.
#[derive(Clone, Copy)]
pub(super) struct ListIndex(pub usize);

/// Total element count of a parent's sibling slice.
#[derive(Clone, Copy)]
pub(super) struct ListLen(pub usize);

/// Internal lookup miss converted to `SyntaxValue::Absent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OxcFactMiss {
    /// Value is not statically known.
    Dynamic,
    /// Node does not resolve to a binding.
    Binding,
    /// Node is not a regular-expression carrier.
    Pattern,
}

/// Outcome of inspecting a borrowed UTF-8 static name without heap allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StaticNameBytes<R> {
    /// Node does not carry a static name text value.
    Absent,
    /// Callback executed on the borrowed UTF-8 bytes and produced `R`.
    Found(R),
}

/// Lazy `Scoping`-only semantic model built on first binding/edge query when no full model exists.
pub(super) enum LazyScoping<'ast> {
    /// No scoping model has been constructed yet.
    Unbuilt,
    /// Lazily constructed `Scoping`-only `Semantic` (`with_build_nodes(false)`, `with_cfg(false)`).
    Built(Box<Semantic<'ast>>),
}

/// Bundled query parameters for `semantics_locate::resolve_and_locate_edge`.
#[derive(Clone, Copy)]
pub(super) struct SemanticEdgeQuery<'ast> {
    /// Program root node.
    pub root: OxcNode<'ast>,
    /// Source byte length.
    pub source_len: Offset,
    /// Target semantic edge (`Declaration` or `Shadowed`).
    pub edge: ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge,
    /// Whether to populate the ancestor chain vector.
    pub track_ancestors: Flag,
}

/// Borrowed context for resolving immutable variable alias chains over `Scoping` + `LocateCache`.
#[derive(Clone, Copy)]
pub(super) struct ResolveCtx<'a, 'ast> {
    /// Active scoping table.
    pub scopes: &'a oxc_semantic::Scoping,
    /// Program root node.
    pub root: OxcNode<'ast>,
    /// Source byte length.
    pub source_len: Offset,
}

/// Borrowed file context for evaluating `Pattern*` properties.
#[derive(Clone, Copy)]
pub(super) struct PatternEvalCtx<'a, 'ast> {
    /// Live Oxc arena for regex AST allocation.
    pub arena: &'ast Allocator,
    /// Full UTF-8 source text.
    pub source: SourceText<'ast>,
    /// Active scoping lookup result.
    pub scoping: ScopingRef<'a>,
    /// Program root node.
    pub root: OxcNode<'ast>,
    /// Source byte length.
    pub source_len: Offset,
}

/// Active borrowed `Scoping` lookup result.
#[derive(Clone, Copy)]
pub(super) enum ScopingRef<'a> {
    /// Program is empty and has no scoping table.
    Absent,
    /// Active scoping table ready for O(1) symbol/reference queries.
    Present(&'a oxc_semantic::Scoping),
}

/// Per-file parse inputs passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct OxcViewSpec<'ast> {
    /// Parsed Oxc program and optional tokens.
    pub parsed: &'ast ParserReturn<'ast>,
    /// Live Oxc arena.
    pub arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    pub source: SourceText<'ast>,
    /// Source byte length.
    pub source_len: Offset,
    /// Sound absent-node bitmask fused into `early_syntax::collect`.
    pub absent_nodes: KindMask,
    /// Worker-local reusable non-`'ast` scratch buffers lent for this file walk.
    pub scratch: &'ast mut OxcTreeScratch,
}
