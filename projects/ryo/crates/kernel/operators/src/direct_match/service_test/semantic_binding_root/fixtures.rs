//! Shared semantic syntax-tree provider and fixtures for binding-root tests.

#![cfg(test)]

use super::super::harness::fixtures as harness;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingState, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_EMPTY;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_UNBOUND_NAME;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SemanticSummaryMask, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList,
    TokenKindMasks, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, OrBranches, StructuralEdge, StructuralFactValue, StructuralMatch,
    StructuralTest,
};
use std::cell::{Cell, RefCell};

#[derive(Clone)]
pub(super) struct SemNode {
    facts: NodeFacts,
    pub(super) children: Vec<usize>,
    pub(super) reads: Option<i64>,
    pub(super) value_reads: Option<i64>,
    pub(super) writes: Option<i64>,
    pub(super) binding_state: Option<&'static str>,
    pub(super) shadowed_target: Option<usize>,
    pub(super) flow_reachable: Option<i64>,
    pub(super) flow_implicit_return: Option<i64>,
}

impl SemNode {
    pub(super) fn base(kind: u16, start: u32, end: u32) -> Self {
        Self {
            facts: NodeFacts {
                kind: KindBits(kind),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: harness::span(start, end),
            },
            children: Vec::new(),
            reads: None,
            value_reads: None,
            writes: None,
            binding_state: None,
            shadowed_target: None,
            flow_reachable: None,
            flow_implicit_return: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct SemNodeId(pub(super) usize);

#[derive(Default)]
pub(super) struct SemStorage;

pub(super) struct SemWalk<'a, 't, V> {
    tree: &'a SemTree<'t>,
    visitor: &'a mut V,
}

impl<'a, 't, V: PreorderVisitorServicePort<SemNodeId> + 'a> From<(&'a SemTree<'t>, &'a mut V)>
    for SemWalk<'a, 't, V>
{
    fn from((tree, visitor): (&'a SemTree<'t>, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<V: PreorderVisitorServicePort<SemNodeId>> SemWalk<'_, '_, V> {
    fn walk_node(&mut self, id: SemNodeId) -> Result<(), WalkError> {
        let node = &self.tree.nodes[id.0];
        match self.visitor.interest(node.facts.kind) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => {
                for &child in &node.children {
                    self.walk_node(SemNodeId(child))?;
                }
            }
            NodeInterest::AncestorsOnly => {
                if !node.children.is_empty()
                    && self.visitor.enter_ancestor(id, node.facts.kind)?
                        != WalkDecision::SkipSubtree
                {
                    for &child in &node.children {
                        self.walk_node(SemNodeId(child))?;
                    }
                    self.visitor.leave(id);
                }
            }
            NodeInterest::Visit => {
                if node.children.is_empty() {
                    self.visitor.visit_leaf(id, node.facts)?;
                } else if self.visitor.enter(id, node.facts)? != WalkDecision::SkipSubtree {
                    for &child in &node.children {
                        self.walk_node(SemNodeId(child))?;
                    }
                    self.visitor.leave(id);
                } else {
                    // Visitor pruned subtree intentionally.
                }
            }
        }
        Ok(())
    }
}

impl<V: PreorderVisitorServicePort<SemNodeId>> PreorderWalkServicePort for SemWalk<'_, '_, V> {
    fn run(mut self) -> Result<(), WalkError> {
        self.tree
            .preorder_runs
            .set(self.tree.preorder_runs.get() + 1);
        self.walk_node(SemNodeId(0))
    }
}

pub(super) struct SemTree<'a> {
    pub(super) nodes: &'a [SemNode],
    pub(super) summary: FileSemanticSummary,
    pub(super) absent_nodes: AbsentNodeMask,
    preorder_runs: &'a Cell<usize>,
    summary_calls: &'a Cell<usize>,
    fact_calls: &'a Cell<usize>,
    semantic_edge_calls: &'a Cell<usize>,
    pub(super) binding_calls: &'a RefCell<Vec<BindingNodeFilter>>,
}

impl<'t> SyntaxTreeServicePort for SemTree<'t> {
    type Node = SemNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = SemWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        SemNodeId(0)
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.nodes[node.0].facts
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.nodes[node.0].facts.kind
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.nodes[node.0].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        out.0
            .extend(self.nodes[node.0].children.iter().copied().map(SemNodeId));
    }
    fn field_children(
        &self,
        _node: Self::Node,
        _field: FieldCode,
        _out: &mut NodeList<Self::Node>,
    ) {
    }
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn span_tokens(
        &self,
        _node: Self::Node,
        _span: ByteSpan,
        _selection: TokenSelection,
        _out: &mut SyntaxTokenList,
    ) {
    }
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        self.absent_nodes
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.fact_calls.set(self.fact_calls.get() + 1);
        let item = &self.nodes[node.0];
        let val = match property {
            SyntaxProperty::BindingReads => item
                .reads
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::BindingValueReads => item
                .value_reads
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::BindingWrites => item
                .writes
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::BindingState => match item.binding_state {
                Some("unbound") => SyntaxValue::BindingState(BindingState::Unbound),
                Some("alternative-declarations") => {
                    SyntaxValue::BindingState(BindingState::AlternativeDeclarations)
                }
                Some(text) => SyntaxValue::Text(text.into()),
                None => SyntaxValue::Absent,
            },
            SyntaxProperty::FlowReachable => item
                .flow_reachable
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::FlowImplicitReturn => item
                .flow_implicit_return
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::RangeStart
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::ScopeId
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ConstantKey => SyntaxValue::Absent,
        };
        Ok(val)
    }
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if property == SyntaxProperty::BindingState
            && let Some(text) = self.nodes[node.0].binding_state
        {
            return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(text.as_bytes())));
        }
        Ok(SyntaxFactBytes::Absent)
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
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        self.summary_calls.set(self.summary_calls.get() + 1);
        self.summary
    }
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        self.binding_calls.borrow_mut().push(filter);
        for (idx, item) in self.nodes.iter().enumerate() {
            let matches = match filter {
                BindingNodeFilter::ZeroRead => item.reads == Some(0),
                BindingNodeFilter::ZeroValueRead => item.value_reads == Some(0),
                BindingNodeFilter::SingleRead => item.reads == Some(1),
                BindingNodeFilter::Unbound => item.binding_state == Some("unbound"),
                BindingNodeFilter::AlternativeDeclarations => {
                    item.binding_state == Some("alternative-declarations")
                }
                BindingNodeFilter::Shadowed => item.shadowed_target.is_some(),
                BindingNodeFilter::WriteWithoutRead => {
                    item.writes.is_some_and(|cnt| cnt > 0) && item.reads == Some(0)
                }
                BindingNodeFilter::AllBindings => {
                    item.reads.is_some()
                        || item.value_reads.is_some()
                        || item.binding_state.is_some()
                        || item.shadowed_target.is_some()
                }
            };
            if matches {
                out.0.push(SemNodeId(idx));
            }
        }
    }
    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        self.semantic_edge_calls
            .set(self.semantic_edge_calls.get() + 1);
        match edge {
            SemanticEdge::Shadowed => self.nodes[node.0]
                .shadowed_target
                .map_or(NodeLookup::Absent, |target| {
                    NodeLookup::Found(SemNodeId(target))
                }),
            SemanticEdge::Declaration => NodeLookup::Absent,
        }
    }
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(target) => {
                ancestors.0.push(SemNodeId(0));
                NodeLookup::Found(target)
            }
            NodeLookup::Absent => NodeLookup::Absent,
        }
    }
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
}

pub(super) struct SemProvider {
    pub(super) nodes: Vec<SemNode>,
    pub(super) summary: FileSemanticSummary,
    pub(super) absent_nodes: AbsentNodeMask,
    pub(super) caps: ProviderCapabilities,
    pub(super) preorder_runs: Cell<usize>,
    pub(super) summary_calls: Cell<usize>,
    pub(super) fact_calls: Cell<usize>,
    pub(super) semantic_edge_calls: Cell<usize>,
    pub(super) binding_calls: RefCell<Vec<BindingNodeFilter>>,
}

impl SemProvider {
    pub(super) fn new(
        nodes: Vec<SemNode>,
        summary: FileSemanticSummary,
        caps: ProviderCapabilities,
    ) -> Self {
        Self {
            nodes,
            summary,
            absent_nodes: AbsentNodeMask::Unsupported,
            caps,
            preorder_runs: Cell::new(0),
            summary_calls: Cell::new(0),
            fact_calls: Cell::new(0),
            semantic_edge_calls: Cell::new(0),
            binding_calls: RefCell::new(Vec::new()),
        }
    }

    pub(super) fn with_absent_nodes(mut self, absent_nodes: AbsentNodeMask) -> Self {
        self.absent_nodes = absent_nodes;
        self
    }
}

pub(super) struct SemSession<'a, C>(&'a SemProvider, &'a mut C);

impl<'a, C> From<(&'a SemProvider, TreeSessionContext<'a, C, SemStorage>)> for SemSession<'a, C> {
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a SemProvider, TreeSessionContext<'a, C, SemStorage>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for SemSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = SemTree {
            nodes: &self.0.nodes,
            summary: self.0.summary,
            absent_nodes: self.0.absent_nodes,
            preorder_runs: &self.0.preorder_runs,
            summary_calls: &self.0.summary_calls,
            fact_calls: &self.0.fact_calls,
            semantic_edge_calls: &self.0.semantic_edge_calls,
            binding_calls: &self.0.binding_calls,
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for SemProvider {
    type Storage = SemStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SemSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        SemStorage
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("semantic-binding-root-fixture"))
    }

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.caps
    }
}

pub(super) fn node_plan(
    kind: u16,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    or_groups: Vec<OrBranches>,
) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(kind)],
                tests,
                edges,
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups,
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

pub(super) fn fact_num_plan(
    kind: u16,
    property: SyntaxProperty,
    comparison: Comparison,
    num: i64,
) -> MatchPlan {
    node_plan(
        kind,
        vec![StructuralTest::Fact {
            property,
            comparison,
            value: StructuralFactValue::Number(num.into()),
        }],
        Vec::new(),
        Vec::new(),
    )
}

pub(super) fn build_rich_semantic_tree() -> (Vec<SemNode>, SemanticSummaryMask) {
    let mut root = SemNode::base(0, 0, 80);
    root.children = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

    let mut n1_zero_read = SemNode::base(1, 0, 5);
    n1_zero_read.reads = Some(0);
    n1_zero_read.value_reads = Some(1);

    let mut n2_zero_val_read = SemNode::base(1, 6, 11);
    n2_zero_val_read.reads = Some(2);
    n2_zero_val_read.value_reads = Some(0);

    let mut n3_single_read = SemNode::base(1, 12, 17);
    n3_single_read.reads = Some(1);

    let mut n4_unbound = SemNode::base(1, 18, 23);
    n4_unbound.binding_state = Some("unbound");

    let mut n5_alt_decl = SemNode::base(1, 24, 29);
    n5_alt_decl.binding_state = Some("alternative-declarations");

    let mut n6_shadowed = SemNode::base(1, 30, 35);
    n6_shadowed.shadowed_target = Some(3);

    let mut n7_write_no_read = SemNode::base(1, 36, 41);
    n7_write_no_read.writes = Some(2);
    n7_write_no_read.reads = Some(0);

    let mut n8_unreachable = SemNode::base(2, 42, 47);
    n8_unreachable.flow_reachable = Some(0);

    let mut n9_implicit_ret = SemNode::base(3, 48, 53);
    n9_implicit_ret.flow_implicit_return = Some(1);

    let mut n10_two_reads = SemNode::base(1, 54, 59);
    n10_two_reads.reads = Some(2);

    let full_mask = SEMANTIC_SUMMARY_EMPTY
        | SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING
        | SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING
        | SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING
        | SEMANTIC_SUMMARY_HAS_UNBOUND_NAME
        | SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING
        | SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING
        | SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ
        | SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW
        | SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN;

    let nodes = vec![
        root,
        n1_zero_read,
        n2_zero_val_read,
        n3_single_read,
        n4_unbound,
        n5_alt_decl,
        n6_shadowed,
        n7_write_no_read,
        n8_unreachable,
        n9_implicit_ret,
        n10_two_reads,
    ];
    (nodes, full_mask)
}
