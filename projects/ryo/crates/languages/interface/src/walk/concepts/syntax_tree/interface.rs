//! Pure read-only language facts for one parsed file.

use super::schema::{
    AnnotationKind, FieldChild, NodeFacts, NodeInterest, NodeLookup, NodeOperator, SemanticEdge,
    SiblingEdges, SyntaxToken, TokenSelection, WalkDecision,
};
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use crate::{ByteSpan, FieldCode, Flag, KindBits, Offset, SyntaxProperty};

/// Engine-supplied zero-copy preorder callback honored by `SyntaxTreeServicePort::Preorder`.
///
/// The engine owns all demand, reachability, and pruning decisions; adapters only iterate their
/// native syntax tree in preorder and obey `NodeInterest` and `WalkDecision`.
pub trait PreorderVisitorServicePort<Node: Copy + Eq> {
    /// Classify engine interest for `kind` before materializing `NodeFacts` or invoking `enter`.
    fn interest(&self, kind: KindBits) -> NodeInterest;

    /// Inspect one visited production in preorder and decide whether to descend into its children.
    ///
    /// # Errors
    /// Propagates engine or tree failure to abort traversal immediately.
    fn enter(&mut self, node: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError>;

    /// Notify the visitor after finishing all descendants of a visited node where `enter` returned `Descend`.
    fn leave(&mut self, node: Node);

    /// Fast-path callback for leaf productions guaranteed to have zero child productions.
    ///
    /// Skips ancestor-stack push/pop and `WalkDecision` dispatch when the adapter knows the node is a leaf.
    ///
    /// # Errors
    /// Propagates engine or tree failure to abort traversal immediately.
    fn visit_leaf(&mut self, node: Node, facts: NodeFacts) -> Result<(), WalkError>;
}

/// Bound single-file preorder traversal over an already-bound native syntax tree and visitor.
pub trait PreorderWalkServicePort {
    /// Walk all grammar productions in preorder, honoring engine-owned `NodeInterest` and `WalkDecision`.
    ///
    /// # Errors
    /// Propagates visitor or tree traversal errors.
    fn run(self) -> Result<(), WalkError>;
}

/// Read-only view of a native syntax tree.
///
/// Adapters expose pure native language facts only: zero traversal loops,
/// zero ancestor stacks, zero pruning policy, and zero telemetry orchestration.
pub trait SyntaxTreeServicePort {
    /// Opaque zero-copy handle into the live native syntax tree.
    type Node: Copy + Eq;

    /// Bound preorder traversal session pairing this tree with one engine-owned visitor.
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>: PreorderWalkServicePort
        + From<(&'a Self, &'a mut V)>
    where
        Self: 'a;

    /// Outermost grammar production of this file.
    fn root(&self) -> Self::Node;

    /// Structural kind, incoming role, operator tag, and source span of `node`.
    fn node(&self, node: Self::Node) -> NodeFacts;

    /// Whether `node` is guaranteed to have zero direct child productions.
    ///
    /// Returning `Flag::Lowered` is always sound; returning `Flag::Raised` lets
    /// walkers skip child enumeration completely on terminal productions.
    fn is_leaf(&self, node: Self::Node) -> Flag;

    /// Sibling boundary edges of `node` within its parent's direct child list when known in O(1).
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges;

    /// Direct operator token of `node` resolved lazily in O(1) without scanning child tokens.
    fn operator(&self, node: Self::Node) -> NodeOperator;

    /// Append direct child productions of `node` in grammar order into `out`.
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>);

    /// Append direct child productions of `node` occupying `field` in grammar order into `out`.
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>);

    /// Resolve a singleton direct child production occupying `field` without allocating a buffer.
    ///
    /// Returns `FieldChild::Multiple` when `field` may yield multiple children and the caller
    /// should read via `field_children`.
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node>;

    /// Append direct lexical tokens and trivia owned by `node` (excluding tokens inside
    /// direct child productions) matching `selection` in byte order into `out`.
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>);

    /// Resolve a language fact for `node` lazily on demand.
    ///
    /// # Errors
    /// Reports analysis failure or an unavailable language capability.
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError>;

    /// Resolve a lexical fact for a direct token lazily on demand.
    ///
    /// # Errors
    /// Reports analysis failure or an unavailable language capability.
    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError>;

    /// Collect semantic syntax-error spans when diagnostic verification is explicitly requested.
    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>);

    /// Whether the parsed file may contain at least one lexical token of `kind`.
    ///
    /// Returns `Flag::Lowered` only when `kind` is guaranteed absent from this file.
    fn has_token_kind(&self, kind: KindBits) -> Flag;

    /// Raw source comments in byte order, materialized lazily.
    fn comments(&self) -> &[RawComment];

    /// Logical-line end offset for a construct starting at `offset` (for example, following
    /// multiline string tokens or explicit line continuations).
    fn logical_line_end(&self, offset: Offset) -> Offset;

    /// Optional vocabulary kind of scoped suppression annotations in this grammar.
    fn annotation_kind(&self) -> AnnotationKind;

    /// Control-flow region reachable from `entry`, materialized lazily per region.
    ///
    /// # Errors
    /// Reports graph construction failure or an unavailable language capability.
    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError>;

    /// Resolve a pure language-neutral semantic node-to-node link (`Declaration` or `Shadowed`)
    /// lazily in O(1).
    ///
    /// When `track_ancestors == Flag::Raised`, appends the target node's enclosing ancestor
    /// chain from file root to immediate parent into `ancestors`.
    fn semantic_edge(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        track_ancestors: Flag,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node>;
}
