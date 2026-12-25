//! Pure read-only language facts for one parsed file.

use super::schema::{
    AnnotationKind, FieldChild, NodeFacts, NodeInterest, NodeOperator, SiblingEdges, SyntaxToken,
    TokenSelection, WalkDecision,
};
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FileFlow, RawComment, SyntaxValue};
use crate::{FieldCode, Flag, KindBits, SyntaxProperty};

/// Engine-supplied zero-copy preorder callback honored by `SyntaxTreeServicePort::walk_preorder`.
///
/// The engine owns all demand, reachability, and pruning decisions; adapters only iterate their
/// native syntax tree in preorder and obey `NodeInterest` and `WalkDecision`.
pub trait PreorderVisitor<Node: Copy + Eq> {
    /// Classify engine interest for `kind` before materializing `NodeFacts` or invoking `enter`.
    fn interest(&self, kind: KindBits) -> NodeInterest;

    /// Inspect one visited production in preorder and decide whether to descend into its children.
    ///
    /// # Errors
    /// Propagates engine or tree failure to abort traversal immediately.
    fn enter(&mut self, node: Node, facts: NodeFacts) -> Result<WalkDecision, WalkError>;

    /// Notify the visitor after finishing all descendants of a visited node where `enter` returned `Descend`.
    fn leave(&mut self, _node: Node) {}

    /// Fast-path callback for leaf productions guaranteed to have zero child productions.
    ///
    /// Skips ancestor-stack push/pop and `WalkDecision` dispatch when the adapter knows the node is a leaf.
    ///
    /// # Errors
    /// Propagates engine or tree failure to abort traversal immediately.
    #[inline]
    fn visit_leaf(&mut self, node: Node, facts: NodeFacts) -> Result<(), WalkError> {
        if self.enter(node, facts)? == WalkDecision::Descend {
            self.leave(node);
        }
        Ok(())
    }
}

/// Read-only view of a native syntax tree.
///
/// Adapters expose pure native language facts only: zero traversal loops,
/// zero ancestor stacks, zero pruning policy, and zero telemetry orchestration.
pub trait SyntaxTreeServicePort {
    /// Opaque zero-copy handle into the live native syntax tree.
    type Node: Copy + Eq;

    /// Outermost grammar production of this file.
    fn root(&self) -> Self::Node;

    /// Structural kind, incoming role, operator tag, and source span of `node`.
    fn node(&self, node: Self::Node) -> NodeFacts;

    /// Whether `node` is guaranteed to have zero direct child productions.
    ///
    /// Returning `Flag::Lowered` is always sound; returning `Flag::Raised` lets
    /// walkers skip child enumeration completely on terminal productions.
    #[inline]
    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Lowered
    }

    /// Sibling boundary edges of `node` within its parent's direct child list when known in O(1).
    ///
    /// Defaults to `SiblingEdges::Both` (conservative: neither boundary is ruled out).
    #[inline]
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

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
    #[inline]
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }

    /// Walk all grammar productions in preorder, honoring engine-owned `NodeInterest` and `WalkDecision`.
    ///
    /// Adapters override this to walk their native AST directly in registers without copying
    /// children into intermediate vectors.
    ///
    /// # Errors
    /// Propagates visitor or tree traversal errors.
    fn walk_preorder<V: PreorderVisitor<Self::Node>>(
        &self,
        visitor: &mut V,
    ) -> Result<(), WalkError> {
        enum Frame<N> {
            Enter(N),
            Leave(N),
        }
        let mut stack = Vec::with_capacity(64);
        let mut kids = Vec::with_capacity(16);
        stack.push(Frame::Enter(self.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Leave(node) => visitor.leave(node),
                Frame::Enter(node) => {
                    let facts = self.node(node);
                    let descend = match visitor.interest(facts.kind) {
                        NodeInterest::SkipSubtree => false,
                        NodeInterest::DescendOnly => true,
                        NodeInterest::Visit => {
                            let ok = visitor.enter(node, facts)? == WalkDecision::Descend;
                            if ok {
                                if self.is_leaf(node) == Flag::Lowered {
                                    stack.push(Frame::Leave(node));
                                } else {
                                    visitor.leave(node);
                                }
                            }
                            ok
                        }
                    };
                    if descend && self.is_leaf(node) == Flag::Lowered {
                        kids.clear();
                        self.children(node, &mut kids);
                        for &ch in kids.iter().rev() {
                            stack.push(Frame::Enter(ch));
                        }
                    }
                }
            }
        }
        Ok(())
    }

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
    fn semantic_diagnostics(&self, out: &mut Vec<crate::ByteSpan>);

    /// Whether the parsed file may contain at least one lexical token of `kind`.
    ///
    /// Returns `Flag::Lowered` only when `kind` is guaranteed absent from this file.
    fn has_token_kind(&self, kind: KindBits) -> Flag;

    /// Raw source comments in byte order, materialized lazily.
    fn comments(&self) -> &[RawComment];

    /// Optional vocabulary kind of scoped suppression annotations in this grammar.
    fn annotation_kind(&self) -> AnnotationKind;

    /// Control-flow graph for this file, materialized lazily.
    ///
    /// # Errors
    /// Reports graph construction failure or an unavailable language capability.
    fn flow_graph(&self) -> Result<&FileFlow, WalkError>;
}
