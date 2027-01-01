//! Counting test provider shared by Round-2 and Round-3 keyed descendant regression tests.

#![cfg(test)]

use super::super::super::harness::fixtures::{self as harness, FixtureNode, TestPreorderWalk};
use super::super::fixtures::{self as kd_fixtures, F_NAMES, F_TARGETS, K_DELETE, K_MODULE, K_NAME};
use compact_str::CompactString;
use instrumentation::Off;
use ryo_language::Count;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask;
use ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary, NodeFacts, NodeList,
    NodeLookup, NodeOperator, ScopedDirectiveList, SemanticEdge, SiblingEdges, SyntaxFactBytes,
    SyntaxToken, SyntaxTokenList, TokenSelection,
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
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchProperty, Navigation, Seal, StructuralTest,
};
use ryo_plan::query_builder::interface::QueryBuilderServicePort;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, QueryEdgeKeySpec, QuerySpec, Shape,
};
use ryo_plan::query_builder::types::{BranchCount, ContextAxis, ContextPath};
use ryo_relations::description::types::MultiValuedFields;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use std::cell::Cell;

pub(super) struct CountingDescProvider {
    pub(super) nodes: Vec<FixtureNode>,
    pub(super) static_names: Vec<Option<String>>,
    pub(super) children_calls: Cell<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct CountingDescNodeId(usize);

#[derive(Default)]
pub(super) struct CountingDescStorage;

struct CountingDescTree<'a>(&'a CountingDescProvider);

impl SyntaxTreeServicePort for CountingDescTree<'_> {
    type Node = CountingDescNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        CountingDescNodeId(0)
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
        self.0.children_calls.set(self.0.children_calls.get() + 1);
        out.0.extend(
            self.0.nodes[node.0]
                .children
                .iter()
                .copied()
                .map(CountingDescNodeId),
        );
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        self.0.children_calls.set(self.0.children_calls.get() + 1);
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(CountingDescNodeId(child));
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
            return Ok(SyntaxValue::Text(CompactString::from(name.as_str())));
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

pub(super) struct CountingDescSession<'a, C>(&'a CountingDescProvider, &'a mut C);

impl<'a, C>
    From<(
        &'a CountingDescProvider,
        TreeSessionContext<'a, C, CountingDescStorage>,
    )> for CountingDescSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (
            &'a CountingDescProvider,
            TreeSessionContext<'a, C, CountingDescStorage>,
        ),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for CountingDescSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = CountingDescTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for CountingDescProvider {
    type Storage = CountingDescStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CountingDescSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        CountingDescStorage
    }
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("counting-desc-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}

pub(super) fn r2_13_vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("module".to_owned())],
        language: LanguageName::from("py".to_owned()),
        kinds: [
            "unused", "module", "import", "alias", "delete", "name", "expr", "block",
        ]
        .map(|w| KindWord::from(w.to_owned()))
        .to_vec(),
        fields: ["", "names", "targets"]
            .map(|w| FieldWord::from(w.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    }
}

pub(in super::super) fn make_query_builder() -> impl QueryBuilderServicePort {
    let pat = ryo_plan::pattern_lower::factory::new(
        ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
        Off,
    );
    let cmp = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(Off);
    let core = ryo_plan::query_builder::concepts::builder::factory::new(pat, cmp, Off);
    ryo_plan::query_builder::factory::new(core, Off)
}

pub(in super::super) fn named_node(kind: &str, name: &str) -> AutoAnchor {
    let mut node = AutoAnchor::kind(kind);
    node.auto_bind = CaptureBinding::Named(name.into());
    node
}

pub(in super::super) fn sealed_edge(
    axis: ContextAxis,
    seal: BranchCount,
    target: impl Into<Shape>,
) -> ContextEdge {
    ContextEdge {
        axis,
        path: ContextPath::Direct,
        seal,
        key: QueryEdgeKeySpec::Auto,
        target: target.into(),
    }
}

pub(in super::super) fn lower_r3_spec(spec: &QuerySpec) -> MatchPlan {
    let vocab = r2_13_vocab();
    let builder = make_query_builder();
    let caps = ProviderCapabilities {
        multi_valued_fields: MultiValuedFields::EMPTY | FieldCode(F_NAMES) | FieldCode(F_TARGETS),
        ..harness::test_caps()
    };
    builder
        .build_match(spec, &vocab, Count(8), caps)
        .expect("query lowers cleanly")
}

pub(super) fn build_outer_bound_plan(keyed: bool) -> MatchPlan {
    let (d_key, dn_cap, dn_tests) = if keyed {
        (
            kd_fixtures::static_name_key(1, 0),
            CaptureMode::KeyOnly(Count(1)),
            Vec::new(),
        )
    } else {
        (
            EdgeKey::Unkeyed,
            CaptureMode::Local,
            vec![kd_fixtures::static_name_join(0)],
        )
    };
    let del_edge = kd_fixtures::direct_edge(
        Navigation::Descendant,
        Seal::Exists,
        d_key,
        kd_fixtures::shape(
            K_DELETE,
            CaptureMode::Local,
            vec![StructuralTest::Join {
                other_slot: Count(0),
                other_prop: MatchProperty::Start,
                self_prop: MatchProperty::Start,
                comparison: Comparison::Greater,
            }],
            vec![kd_fixtures::direct_edge(
                Navigation::Field(FieldCode(F_TARGETS)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                kd_fixtures::shape(K_NAME, dn_cap, dn_tests, Vec::new()),
            )],
        ),
    );
    kd_fixtures::single_plan(
        kd_fixtures::shape(
            K_MODULE,
            CaptureMode::Local,
            Vec::new(),
            vec![kd_fixtures::import_alias_desc_edge(), del_edge],
        ),
        Vec::new(),
    )
}
