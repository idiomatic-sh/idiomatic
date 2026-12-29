//! Pure read-only language facts for one parsed file.

use super::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts,
    NodeInterest, NodeLookup, NodeOperator, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenKindMasks, TokenSelection, WalkDecision,
};
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use crate::{ByteSpan, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use core::hash::Hash;

/// Engine-supplied zero-copy preorder callback honored by `SyntaxTreeServicePort::Preorder`.
///
/// The engine owns all demand, reachability, and pruning decisions; adapters only iterate their
/// native syntax tree in preorder and obey `NodeInterest` and `WalkDecision`.
pub trait PreorderVisitorServicePort<Node: Copy + Eq> {
    /// Classify engine interest for `kind` before materializing `NodeFacts` or invoking `enter`.
    fn interest(&self, kind: KindBits) -> NodeInterest;

    /// Classify pure structural engine interest for `kind` inside a `DescendStructuralOnly`
    /// subtree (excluding token-root span checks).
    fn structural_interest(&self, kind: KindBits) -> NodeInterest;

    /// Inspect one visited production in preorder and decide whether to descend into its children.
    ///
    /// # Errors
    /// Propagates engine or tree failure to abort traversal immediately.
    fn enter(&mut self, node: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError>;

    /// Fast-path callback for non-active productions whose interest was classified as `AncestorsOnly`.
    ///
    /// Pushes `(node, kind)` onto the ancestor stack without materializing span or operator tag.
    ///
    /// # Errors
    /// Propagates engine or tree failure to abort traversal immediately.
    fn enter_ancestor(&mut self, node: Node, kind: KindBits) -> Result<WalkDecision, WalkError>;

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
    type Node: Copy + Eq + Hash;

    /// Bound preorder traversal session pairing this tree with one engine-owned visitor.
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>: PreorderWalkServicePort
        + From<(&'a Self, &'a mut V)>
    where
        Self: 'a;

    /// Outermost grammar production of this file.
    fn root(&self) -> Self::Node;

    /// Structural kind, incoming role, operator tag, and source span of `node`.
    fn node(&self, node: Self::Node) -> NodeFacts;

    /// Fast O(1) structural kind lookup for `node` without computing source span or operator tag.
    fn node_kind(&self, node: Self::Node) -> KindBits;

    /// Inspect a single-value textual or key language fact as borrowed UTF-8 bytes without heap allocation.
    ///
    /// Returns `Ok(FactBytesMatch::Found(r))` when `property` yields a textual or structural key value
    /// and `inspect` ran on its bytes, or `Ok(FactBytesMatch::Absent)` when `property` is absent or
    /// non-textual.
    ///
    /// Uniform `ExpressionKey` contract: any adapter advertising `SyntaxProperty::ExpressionKey` in
    /// `ProviderCapabilities::supported_properties` MUST serve `SyntaxProperty::ExpressionKey` from
    /// `with_fact_bytes` with the exact same UTF-8 bytes as `fact(node, SyntaxProperty::ExpressionKey)`
    /// (`expr.shape.as_bytes()` for `SyntaxValue::Expression(expr)`, `text.as_bytes()` for
    /// `SyntaxValue::Text(text)`, and `FactBytesMatch::Absent` when `fact` returns `SyntaxValue::Absent`).
    ///
    /// # Errors
    /// Propagates analysis failure or an unavailable language capability.
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError>;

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

    /// Append all lexical tokens and trivia owned by `node` or any of its descendants
    /// matching `selection` into `out`.
    ///
    /// Adapters with a flat token buffer implement this in O(log T + k) without walking
    /// descendant AST productions; other adapters delegate to
    /// `syntax_tree::service::collect_span_tokens`.
    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    );

    /// Append all lexical tokens and trivia in the file matching `selection` into `out`.
    ///
    /// Adapters with a flat token buffer implement this in O(T) without walking the AST;
    /// other adapters delegate to `syntax_tree::service::collect_file_tokens`.
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>);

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

    /// Guaranteed-absent AST kind bitset for this file when supported by this adapter.
    fn absent_node_mask(&self) -> AbsentNodeMask;

    /// File-level present and consecutive-significant adjacent lexical token kind masks when supported.
    fn token_kind_masks(&self) -> TokenKindMasks;

    /// Whether the parsed file may contain at least one lexical token of `kind`.
    ///
    /// Returns `Flag::Lowered` only when `kind` is guaranteed absent from this file.
    fn has_token_kind(&self, kind: KindBits) -> Flag;

    /// Raw source comments in byte order, materialized lazily.
    fn comments(&self) -> &[RawComment];

    /// Logical-line end offset for a construct starting at `offset` (for example, following
    /// multiline string tokens or explicit line continuations).
    fn logical_line_end(&self, offset: Offset) -> Offset;

    /// Append scoped syntax attribute directives declared in this file into `out`.
    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>);

    /// File-level semantic summary bitmask when supported by this adapter.
    fn semantic_summary(&self) -> FileSemanticSummary;

    /// Append indexed semantic binding nodes matching `filter` into `out` in `O(matching_bindings)` time.
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<Self::Node>);

    /// Control-flow region reachable from `entry`, materialized lazily per region.
    ///
    /// # Errors
    /// Reports graph construction failure or an unavailable language capability.
    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError>;

    /// Resolve a pure language-neutral semantic node-to-node link (`Declaration` or `Shadowed`)
    /// lazily in O(1) without materializing the target's ancestor chain.
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node>;

    /// Resolve a pure language-neutral semantic node-to-node link (`Declaration` or `Shadowed`)
    /// lazily in O(1) and append the target node's enclosing ancestor chain from file root to
    /// immediate parent into `ancestors`.
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node>;

    /// Fast O(1) presence test for a semantic link (`Declaration` or `Shadowed`) without
    /// materializing the target AST node or ancestor chain.
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag;
}

/// Read-only lexical view of a rejected source file when the provider still exposes lexical facts.
pub trait LexicalFileServicePort {
    /// Append all lexical tokens and trivia in the file matching `selection` into `out`.
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>);

    /// Resolve a lexical fact for a token lazily on demand.
    ///
    /// # Errors
    /// Reports analysis failure or an unavailable language capability.
    fn token_fact(
        &self,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError>;

    /// File-level present and consecutive-significant adjacent lexical token kind masks when supported.
    fn token_kind_masks(&self) -> TokenKindMasks;

    /// Whether the file may contain at least one lexical token of `kind`.
    ///
    /// Returns `Flag::Lowered` only when `kind` is guaranteed absent from this file.
    fn has_token_kind(&self, kind: KindBits) -> Flag;

    /// Raw source comments in byte order, materialized lazily.
    fn comments(&self) -> &[RawComment];

    /// Logical-line end offset for a construct starting at `offset`.
    fn logical_line_end(&self, offset: Offset) -> Offset;
}
