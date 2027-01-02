//! Shared counting syntax-tree provider fixtures for Tier-3 fast-gate tests.

#![cfg(test)]

use super::super::super::concepts::decision_dag::interface::{
    DagInput, DagOutput, DecisionDagServicePort, DecisionDagSessionServicePort as _,
    ScopedGuardMask,
};
use super::super::super::concepts::matched_hits::schema::MatchedHits;
use super::super::super::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use super::super::super::concepts::screener::types::ScreenScratch;
use super::super::super::concepts::vm_ir::schema::{SourceBytes, TRIE_EMPTY};
use super::super::super::schema::DirectProgram;
use super::super::harness::fixtures::{self as harness, TestPreorderWalk};
use ryo_language::ProviderCapabilities;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    UNSUPPORTED_TOKEN_KIND_MASKS,
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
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
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use std::cell::Cell;

pub(super) struct CountingNode {
    pub(super) facts: NodeFacts,
    pub(super) children: Vec<usize>,
    pub(super) fact_number: Option<i64>,
    pub(super) name: Option<&'static str>,
    pub(super) reads: Cell<usize>,
    pub(super) materialized: Cell<usize>,
    pub(super) fail_read: Cell<Flag>,
    pub(super) has_shadowed: Flag,
}

pub(super) struct CountingProvider {
    pub(super) nodes: Vec<CountingNode>,
    pub(super) absent_nodes: AbsentNodeMask,
    pub(super) field_child_calls: Cell<usize>,
    pub(super) field_children_calls: Cell<usize>,
    pub(super) children_calls: Cell<usize>,
    pub(super) fact_calls: Cell<usize>,
    pub(super) capabilities: ProviderCapabilities,
    pub(super) sem_edge_calls: Cell<usize>,
}

impl CountingProvider {
    pub(super) fn new(nodes: Vec<CountingNode>) -> Self {
        Self {
            nodes,
            absent_nodes: AbsentNodeMask::Unsupported,
            field_child_calls: Cell::new(0),
            field_children_calls: Cell::new(0),
            children_calls: Cell::new(0),
            fact_calls: Cell::new(0),
            capabilities: harness::test_caps(),
            sem_edge_calls: Cell::new(0),
        }
    }

    pub(super) fn with_absent_nodes(nodes: Vec<CountingNode>, absent: AbsentNodeMask) -> Self {
        Self {
            absent_nodes: absent,
            ..Self::new(nodes)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct CountingNodeId(pub(super) usize);

#[derive(Default)]
pub(super) struct CountingStorage;

pub(super) struct CountingTree<'a>(pub(super) &'a CountingProvider);

impl SyntaxTreeServicePort for CountingTree<'_> {
    type Node = CountingNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        CountingNodeId(0)
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.0.nodes[node.0].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        let entry = &self.0.nodes[node.0];
        entry.materialized.set(entry.materialized.get() + 1);
        entry.facts
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.0.nodes[node.0].facts.kind
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        self.0
            .field_child_calls
            .set(self.0.field_child_calls.get() + 1);
        let mut found: Option<usize> = None;
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                if found.is_some() {
                    return FieldChild::Multiple;
                }
                found = Some(child);
            }
        }
        match found {
            Some(child) => FieldChild::Single(CountingNodeId(child)),
            None => FieldChild::Absent,
        }
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        self.0
            .field_children_calls
            .set(self.0.field_children_calls.get() + 1);
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(CountingNodeId(child));
            }
        }
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        self.0.children_calls.set(self.0.children_calls.get() + 1);
        out.0.extend(
            self.0.nodes[node.0]
                .children
                .iter()
                .copied()
                .map(CountingNodeId),
        );
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        self.0.absent_nodes
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
    }
    fn fact(&self, node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.0.fact_calls.set(self.0.fact_calls.get() + 1);
        Ok(match self.0.nodes[node.0].fact_number {
            Some(num) => SyntaxValue::Number(num.into()),
            None => SyntaxValue::Absent,
        })
    }
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        let entry = &self.0.nodes[node.0];
        if property == SyntaxProperty::StaticName {
            entry.reads.set(entry.reads.get() + 1);
            if entry.fail_read.get() == Flag::Raised {
                return Err(WalkError::Unsupported);
            }
            if let Some(name) = entry.name {
                return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(name.as_bytes())));
            }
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
    fn span_tokens(
        &self,
        _node: Self::Node,
        _span: ByteSpan,
        _selection: TokenSelection,
        _out: &mut SyntaxTokenList,
    ) {
    }
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        if edge == SemanticEdge::Shadowed && self.0.nodes[node.0].has_shadowed == Flag::Raised {
            NodeLookup::Found(node)
        } else {
            NodeLookup::Absent
        }
    }
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        self.semantic_edge(node, edge)
    }
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        self.0.sem_edge_calls.set(self.0.sem_edge_calls.get() + 1);
        if edge == SemanticEdge::Shadowed {
            self.0.nodes[node.0].has_shadowed
        } else {
            Flag::Lowered
        }
    }
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}
    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
}

pub(super) struct CountingSession<'a, C>(&'a CountingProvider, &'a mut C);

impl<'a, C>
    From<(
        &'a CountingProvider,
        TreeSessionContext<'a, C, CountingStorage>,
    )> for CountingSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (
            &'a CountingProvider,
            TreeSessionContext<'a, C, CountingStorage>,
        ),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for CountingSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = CountingTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for CountingProvider {
    type Storage = CountingStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CountingSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        CountingStorage
    }
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("dag-counting-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        EMPTY_WALK_VOCABULARY
    }
    fn capabilities(&self) -> ProviderCapabilities {
        self.capabilities
    }
}

pub(super) fn node(
    kind: u16,
    field: u16,
    start: u32,
    end: u32,
    tag: OperatorTag,
    children: Vec<usize>,
) -> CountingNode {
    CountingNode {
        facts: NodeFacts {
            kind: KindBits(kind),
            field: FieldCode(field),
            span: ByteSpan {
                start: Offset(start),
                end: Offset(end),
            },
            tag,
        },
        children,
        fact_number: None,
        name: None,
        reads: Cell::new(0),
        materialized: Cell::new(0),
        fail_read: Cell::new(Flag::Lowered),
        has_shadowed: Flag::Lowered,
    }
}

pub(super) fn plan(root: StructuralMatch) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

pub(super) fn shape(
    kinds: Vec<KindBits>,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds,
        tests,
        edges,
        capture,
    }
}

pub(super) fn edge(navigation: Navigation, seal: Seal, target: StructuralMatch) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
    }
}

pub(super) fn prepare_tables_for<S>(
    sc: &S,
    scratch: &mut ScreenScratch,
    tree: &CountingTree<'_>,
    program: &DirectProgram,
    source: SourceBytes<'_>,
) where
    S: ScreenerServicePort,
{
    let mut tbl = S::TableSession::from((sc, scratch, tree));
    let _plan = tbl.prepare_tables(program, source);
}

pub(super) fn dispatch_single_root<S, D>(
    sc: &S,
    sc_scratch: &ScreenScratch,
    dispatcher: &D,
    tree: &CountingTree<'_>,
    program: &DirectProgram,
    root_idx: usize,
    src: &[u8],
) -> Result<(usize, usize, usize, u64, u64), WalkError>
where
    S: ScreenerServicePort,
    D: DecisionDagServicePort,
{
    let view = sc.active_view(sc_scratch);
    let root_node = CountingNodeId(root_idx);
    let root_facts = tree.node(root_node);
    let kidx = usize::from(u16::from(root_facts.kind));
    let trie_id = view
        .effective_kind_trie
        .get(kidx)
        .copied()
        .unwrap_or(TRIE_EMPTY);
    let mut td_scratch = dispatcher.new_scratch();
    dispatcher.reset_file(&mut td_scratch, Count(program.body.clauses.len()));
    let mut cands = Vec::new();
    let mut resumes = Vec::new();
    let mut hits = MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    };
    let lo = usize::try_from(root_facts.span.start.0).unwrap_or(0);
    let hi = usize::try_from(root_facts.span.end.0).unwrap_or(src.len());
    {
        let mut session = D::Session::from((dispatcher, &mut td_scratch, tree));
        session.dispatch(
            view,
            DagInput {
                program,
                source: SourceBytes(src),
                ancestors: &[],
                root: root_node,
                root_facts,
                nbytes: SourceBytes(&src[lo..hi]),
                trie_id,
                active_guards: ScopedGuardMask(0),
            },
            DagOutput {
                candidates: &mut cands,
                resumes: &mut resumes,
                hits: &mut hits,
            },
        )?;
    }
    Ok((
        cands.len(),
        resumes.len(),
        hits.headers.len(),
        td_scratch.direct_leaf_emits_for_test().0,
        td_scratch.resume_leaf_emits_for_test().0,
    ))
}
