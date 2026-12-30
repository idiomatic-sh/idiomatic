//! Contract tests for `TokenCollectorServicePort`.

use super::factory;
use super::interface::TokenCollectorServicePort;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use crate::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use crate::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FieldChild, FileSemanticSummary, KindMask, NodeFacts,
    NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxFactBytes, SyntaxToken, TokenKindMasks, TokenProbe, TokenSelection, TokenSignificance,
};
use crate::{ByteSpan, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use instrumentation::Off;

struct TinyTree {
    tokens: [SyntaxToken; 2],
}

struct NoopPreorder;

impl<'a, V> From<(&'a TinyTree, &'a mut V)> for NoopPreorder {
    fn from(_: (&'a TinyTree, &'a mut V)) -> Self {
        Self
    }
}

impl PreorderWalkServicePort for NoopPreorder {
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl SyntaxTreeServicePort for TinyTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = NoopPreorder
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0_usize
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(if node == 0_usize { 1_u16 } else { 2_u16 }),
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: self.tokens[node].span,
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node == 0_usize {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        if node == 0_usize {
            out.push(1_usize);
        }
    }

    fn field_children(&self, _node: Self::Node, _field: FieldCode, _out: &mut Vec<Self::Node>) {}

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let token = self.tokens[node];
        if selection[TokenProbe {
            kind: token.kind,
            significance: token.significance,
        }] == Flag::Raised
        {
            out.push(token);
        }
    }

    fn fact_bytes(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<Self::Node>) {}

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

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        factory::new(Off, self).collect_span_tokens(node, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        factory::new(Off, self).collect_file_tokens(selection, out);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

#[test]
fn collect_span_and_file_tokens_respect_selection() {
    let span = |start: u32, end: u32| ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    };
    let tree = TinyTree {
        tokens: [
            SyntaxToken {
                kind: KindBits(10),
                field: FieldCode::NO_FIELD,
                span: span(0, 4),
                significance: TokenSignificance::Trivia,
            },
            SyntaxToken {
                kind: KindBits(11),
                field: FieldCode::NO_FIELD,
                span: span(4, 8),
                significance: TokenSignificance::Significant,
            },
        ],
    };
    let subject = factory::new(Off, &tree);
    check(&subject, &tree.tokens);
}

fn check(subject: &impl TokenCollectorServicePort<Node = usize>, expected: &[SyntaxToken; 2]) {
    let mut all = Vec::new();
    subject.collect_file_tokens(TokenSelection::All, &mut all);
    assert_eq!(all, expected);

    let mut sig = Vec::new();
    subject.collect_span_tokens(0_usize, TokenSelection::SignificantOnly, &mut sig);
    assert_eq!(sig, vec![expected[1]]);

    let mut mask = KindMask::EMPTY;
    mask.extend([KindBits(10)]);
    let mut masked = Vec::new();
    subject.collect_file_tokens(TokenSelection::Only(mask), &mut masked);
    assert_eq!(masked, vec![expected[0]]);
}
