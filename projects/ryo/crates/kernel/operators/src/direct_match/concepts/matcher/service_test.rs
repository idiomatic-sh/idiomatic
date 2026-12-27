//! Unit proof for `MatcherServicePort`.

use super::factory;
use super::interface::{MatcherServicePort, MatcherSessionServicePort as _};
use super::types::{MatchTarget, NodeStep, RootTokenCache};
use crate::direct_match::concepts::vm_ir::ops::{VmOp, VmProgram};
use crate::direct_match::schema::internal::{CompiledPolicy, TokenRootPresence};
use crate::direct_match::schema::{
    ClauseId, CompiledClause, DescendBits, MatcherTiming, RuleOrdinal, SourceBytes,
};
use instrumentation::{Instruments as _, Off};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup, NodeOperator, OperatorTag,
    SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{LineSpatialFilter, MatchExtent};

struct EmptyTree;

struct EmptyPreorderWalk<'a, V>(&'a EmptyTree, &'a mut V);

impl<'a, V> From<(&'a EmptyTree, &'a mut V)> for EmptyPreorderWalk<'a, V> {
    fn from((tree, visitor): (&'a EmptyTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<u32>> PreorderWalkServicePort for EmptyPreorderWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let EmptyPreorderWalk(_tree, _visitor) = self;
        Ok(())
    }
}

impl SyntaxTreeServicePort for EmptyTree {
    type Node = u32;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = EmptyPreorderWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0
    }

    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Raised
    }

    fn node(&self, _node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(1),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset(0),
                end: Offset(3),
            },
            tag: OperatorTag::Absent,
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn field_children(&self, _node: Self::Node, _field: FieldCode, _out: &mut Vec<Self::Node>) {}

    fn children(&self, _node: Self::Node, _out: &mut Vec<Self::Node>) {}

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn with_fact_bytes<R>(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Ok(FactBytesMatch::Absent)
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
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
        ryo_language::walk::concepts::syntax_tree::service::collect_span_tokens(
            self, node, selection, out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        ryo_language::walk::concepts::syntax_tree::service::collect_file_tokens(
            self, selection, out,
        );
    }

    fn absent_node_mask(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask {
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks {
        ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks::UNSUPPORTED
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

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
}

fn check<M>(subject: &M)
where
    M: MatcherServicePort,
{
    let tree = EmptyTree;
    let mut session = M::Session::from((subject, &tree));
    let root = tree.root();
    let facts = tree.node(root);
    session.begin_node(root, RootTokenCache::Direct);
    let clause = CompiledClause {
        rule: RuleOrdinal(0),
        clause_in_rule: Count(0),
        vm: VmProgram {
            ops: Box::new([VmOp::Emit]),
            joins: Box::new([]),
            needles: Box::new([]),
        },
        root_needles: Box::new([]),
        token_root: TokenRootPresence::NodeOnly,
        line_spatial: LineSpatialFilter::Any,
        spatial_ref: crate::direct_match::schema::internal::ClauseSpatialRef::None,
        anc_count_queries: Box::new([]),
        extent: MatchExtent::Single,
        file_guards: Box::new([]),
        file_or_groups: Box::new([]),
        conditions: Box::new([]),
        or_groups: Box::new([]),
        policy: CompiledPolicy::Unconditional,
        literal_groups: Box::new([]),
        regex_ids: Box::new([]),
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        has_window: Flag::Lowered,
        uses_index: Flag::Lowered,
        first_byte: [0; 2],
        root_needs_tokens: Flag::Lowered,
        reuses_root_tokens: Flag::Lowered,
        needs_ancestors: Flag::Lowered,
        exclude_in_root: Flag::Lowered,
        req_node_mask: ryo_language::walk::concepts::syntax_tree::schema::KindMask::EMPTY,
        req_node_mask_any: Flag::Lowered,
        req_token_mask: ryo_language::walk::concepts::syntax_tree::schema::KindMask::EMPTY,
        req_token_mask_any: Flag::Lowered,
        required_node_kinds: Box::new([]),
        required_token_kinds: Box::new([]),
        required_adj_token_kind: crate::direct_match::schema::RequiredAdjacentToken::Any,
        descend_bits: DescendBits([0; 16]),
        descend_unknown: Flag::Lowered,
    };
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = Vec::new();
    let mut step = NodeStep {
        source: SourceBytes(b"abc"),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
        timing: MatcherTiming::Unobserved,
    };
    let mut target = MatchTarget {
        step: &mut step,
        hits: &mut hits,
    };
    session
        .match_root(&mut target, ClauseId(0), root, facts, &clause)
        .expect("trivial emit clause should match");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].clause, ClauseId(0));
    assert_eq!(subject.kit().now_ns(), 0);
}

#[test]
fn matcher_emits_root_hit_for_trivial_vm_program() {
    let service = factory::new(Off);
    check(&service);
}
