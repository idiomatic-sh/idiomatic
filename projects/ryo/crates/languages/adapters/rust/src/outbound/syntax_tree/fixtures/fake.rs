//! Deterministic in-memory test double for `SyntaxTreeOutboundPort`.

use super::super::interface::SyntaxTreeOutboundPort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Directive, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FlowRegion, RawComment, ScopedAnnotation, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, NodeFacts, NodeInterest, NodeLookup, NodeOperator,
    OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
    TokenDemand,
};

/// Minimal deterministic `SyntaxTreeOutboundPort` fake for contract tests.
pub(crate) struct SyntaxTreeFake;

/// Bound fake session lending a tiny synthetic Rust tree.
pub(crate) struct FakeSession<'a, C> {
    /// Consumer receiving the tree.
    consumer: &'a mut C,
}

impl<'a, C> From<(&'a SyntaxTreeFake, &'a mut C, &'a mut ())> for FakeSession<'a, C> {
    fn from((_adapter, consumer, ()): (&'a SyntaxTreeFake, &'a mut C, &'a mut ())) -> Self {
        Self { consumer }
    }
}

/// Two-node synthetic tree (root `SourceFile` + single `Fn` child).
struct FakeTree {
    /// Synthetic token slice when `WithTokens` is requested.
    tokens: Box<[SyntaxToken]>,
    /// Synthetic comment list.
    comments: Box<[RawComment]>,
}

/// Node handle in `FakeTree`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FakeNode {
    /// Synthetic `SourceFile` root.
    Root,
    /// Synthetic `Fn` child.
    Item,
}

/// Bound preorder traversal over `FakeTree`.
struct FakePreorderWalk<'a, V>(&'a FakeTree, &'a mut V);

impl<'a, V> From<(&'a FakeTree, &'a mut V)> for FakePreorderWalk<'a, V> {
    fn from((tree, visitor): (&'a FakeTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V> PreorderWalkServicePort for FakePreorderWalk<'_, V>
where
    V: PreorderVisitorServicePort<FakeNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let FakePreorderWalk(tree, visitor) = self;
        let root = tree.root();
        let facts = tree.node(root);
        if visitor.interest(facts.kind) == NodeInterest::SkipSubtree {
            return Ok(());
        }
        Ok(())
    }
}

impl SyntaxTreeServicePort for FakeTree {
    type Node = FakeNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FakePreorderWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        FakeNode::Root
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        match node {
            FakeNode::Root => NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(Node::SourceFile)),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset::from(0),
                    end: Offset::from(34),
                },
            },
            FakeNode::Item => NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(Node::Fn)),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset::from(9),
                    end: Offset::from(33),
                },
            },
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node == FakeNode::Item {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        if node == FakeNode::Root {
            out.push(FakeNode::Item);
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if node == FakeNode::Root && self.node(FakeNode::Item).field == field {
            out.push(FakeNode::Item);
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        out.extend_from_slice(&self.tokens);
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn comments(&self) -> &[RawComment] {
        &self.comments
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn semantic_edge(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _track_ancestors: Flag,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for FakeSession<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        _source: ByteSlice<'_>,
        demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0) {
            return Err(WalkError::Library);
        }
        let tokens: Box<[SyntaxToken]> = if demand == TokenDemand::WithTokens {
            Box::new([SyntaxToken {
                kind: syntax_types::kind_bits(Kind::Token(Token::FnKw)),
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(9),
                    end: Offset::from(11),
                },
                significance: TokenSignificance::Significant,
            }])
        } else {
            Box::new([])
        };
        let tree = FakeTree {
            tokens,
            comments: Box::new([RawComment {
                span: ByteSpan {
                    start: Offset::from(0),
                    end: Offset::from(8),
                },
                body: ByteSpan {
                    start: Offset::from(2),
                    end: Offset::from(8),
                },
            }]),
        };
        C::Walk::from((&mut *self.consumer, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeOutboundPort for SyntaxTreeFake {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FakeSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn directives(
        &self,
        _source: ByteSlice<'_>,
        _annotations: &[ScopedAnnotation],
        facts: &mut Vec<Directive>,
    ) {
        facts.clear();
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
