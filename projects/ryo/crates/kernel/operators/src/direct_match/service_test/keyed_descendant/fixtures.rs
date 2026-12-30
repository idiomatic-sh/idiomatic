//! Shared fixtures and helpers for keyed descendant tests.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, QuietKit, TestPreorderWalk,
};
use compact_str::CompactString;
use instrumentation::Off;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, ScopedDirectiveList, SemanticEdge, SiblingEdges,
    SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal,
    StructuralEdge, StructuralMatch, StructuralTest,
};

pub(super) const K_MODULE: u16 = 1;
pub(super) const K_IMPORT: u16 = 2;
pub(super) const K_ALIAS: u16 = 3;
pub(super) const K_DELETE: u16 = 4;
pub(super) const K_NAME: u16 = 5;
pub(super) const K_EXPR: u16 = 6;
pub(super) const K_BLOCK: u16 = 7;
pub(super) const F_NAMES: u16 = 1;
pub(super) const F_TARGETS: u16 = 2;

pub(super) struct DescTestProvider {
    pub(super) nodes: Vec<FixtureNode>,
    pub(super) static_names: Vec<Option<&'static str>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct DescNodeId(usize);

#[derive(Default)]
pub(super) struct DescTestStorage;

struct DescTestTree<'a>(&'a DescTestProvider);

impl SyntaxTreeServicePort for DescTestTree<'_> {
    type Node = DescNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        DescNodeId(0)
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.0.nodes[node.0].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.0.nodes[node.0].facts
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.0.nodes[node.0].facts.kind
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        out.0.extend(
            self.0.nodes[node.0]
                .children
                .iter()
                .copied()
                .map(DescNodeId),
        );
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(DescNodeId(child));
            }
        }
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName
            && let Some(Some(name)) = self.0.static_names.get(node.0)
        {
            return Ok(SyntaxValue::Text(CompactString::from(*name)));
        }
        Ok(SyntaxValue::Absent)
    }
    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        TokenCollectorServicePort::collect_span_tokens(
            &token_collector_factory::new(Off, self),
            node,
            selection,
            out,
        );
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
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        harness::test_fact_bytes(self, node, property)
    }
}

pub(super) struct DescTestSession<'a, C>(&'a DescTestProvider, &'a mut C);

impl<'a, C>
    From<(
        &'a DescTestProvider,
        TreeSessionContext<'a, C, DescTestStorage>,
    )> for DescTestSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (
            &'a DescTestProvider,
            TreeSessionContext<'a, C, DescTestStorage>,
        ),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for DescTestSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = DescTestTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for DescTestProvider {
    type Storage = DescTestStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = DescTestSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        DescTestStorage
    }
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-keyed-descendant-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}

pub(super) fn shape(
    kind: u16,
    capture: CaptureMode,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(kind)],
        tests,
        edges,
        capture,
    }
}

pub(super) fn direct_edge(
    navigation: Navigation,
    seal: Seal,
    key: EdgeKey,
    target: StructuralMatch,
) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key,
        target,
    }
}

pub(super) fn static_name_key(sibling: usize, owner: usize) -> EdgeKey {
    EdgeKey::Equal {
        sibling: Count(sibling),
        owner: Count(owner),
        property: MatchProperty::Fact(SyntaxProperty::StaticName),
    }
}

pub(super) fn static_name_join(other_slot: usize) -> StructuralTest {
    StructuralTest::Join {
        other_slot: Count(other_slot),
        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        comparison: Comparison::Equal,
    }
}

pub(super) fn single_plan(root: StructuralMatch, conditions: Vec<MatchCondition>) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root,
            conditions,
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

pub(super) fn run_plan(
    provider: &DescTestProvider,
    src: &[u8],
    plan: MatchPlan,
) -> Result<Vec<(u32, u32)>, DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &[plan])?;
    let mut exec = harness::make_exec(provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("desc_keyed.py"),
            ByteSlice::from(src),
        )?
        .hits;
    let mut spans: Vec<(u32, u32)> = hits.iter().map(|hit| (hit.start.0, hit.end.0)).collect();
    spans.sort_unstable();
    Ok(spans)
}

pub(super) fn import_alias_desc_edge() -> StructuralEdge {
    direct_edge(
        Navigation::Descendant,
        Seal::Exists,
        EdgeKey::Unkeyed,
        shape(
            K_IMPORT,
            CaptureMode::Local,
            Vec::new(),
            vec![direct_edge(
                Navigation::Field(FieldCode(F_NAMES)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                shape(K_ALIAS, CaptureMode::Project, Vec::new(), Vec::new()),
            )],
        ),
    )
}
