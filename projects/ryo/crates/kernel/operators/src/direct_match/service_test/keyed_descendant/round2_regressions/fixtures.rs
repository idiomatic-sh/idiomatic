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
    BindingNodeFilter, FieldChild, FileSemanticSummary, NodeFacts, NodeLookup, NodeOperator,
    ScopedDirective, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, TokenSelection,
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
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchProperty, Navigation, Seal, StructuralTest,
};
use ryo_relations::description::types::MultiValuedFields;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;
use std::cell::Cell;

pub(super) struct CountingDescProvider {
    pub(super) nodes: Vec<FixtureNode>,
    pub(super) static_names: Vec<Option<String>>,
    pub(super) children_calls: Cell<usize>,
}

struct CountingDescTree<'a>(&'a CountingDescProvider);

impl SyntaxTreeServicePort for CountingDescTree<'_> {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> usize {
        0
    }
    fn is_leaf(&self, node: usize) -> Flag {
        if self.0.nodes[node].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn sibling_edges(&self, _node: usize) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, _node: usize, _field: FieldCode) -> FieldChild<usize> {
        FieldChild::Multiple
    }
    fn node(&self, node: usize) -> NodeFacts {
        self.0.nodes[node].facts
    }
    fn node_kind(&self, node: usize) -> KindBits {
        self.0.nodes[node].facts.kind
    }
    fn operator(&self, _node: usize) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: usize, out: &mut Vec<usize>) {
        self.0.children_calls.set(self.0.children_calls.get() + 1);
        out.extend_from_slice(&self.0.nodes[node].children);
    }
    fn field_children(&self, node: usize, field: FieldCode, out: &mut Vec<usize>) {
        self.0.children_calls.set(self.0.children_calls.get() + 1);
        for &child in &self.0.nodes[node].children {
            if self.0.nodes[child].facts.field == field {
                out.push(child);
            }
        }
    }
    fn tokens(&self, _node: usize, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn fact(&self, node: usize, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName
            && let Some(Some(name)) = self.0.static_names.get(node)
        {
            return Ok(SyntaxValue::Text(CompactString::from(name.as_str())));
        }
        Ok(SyntaxValue::Absent)
    }
    fn token_fact(
        &self,
        _owner: usize,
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
        out: &mut Vec<SyntaxToken>,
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
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<usize>) {}
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
    fn flow_region(&self, _entry: usize) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn fact_bytes(
        &self,
        node: usize,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        harness::test_fact_bytes(self, node, property)
    }
}

pub(super) struct CountingDescSession<'a, C>(&'a CountingDescProvider, &'a mut C);

impl<'a, C> From<(&'a CountingDescProvider, TreeSessionContext<'a, C, ()>)>
    for CountingDescSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a CountingDescProvider, TreeSessionContext<'a, C, ()>),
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
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CountingDescSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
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

pub(in super::super) fn lower_r3_query(query: &str) -> MatchPlan {
    let vocab = r2_13_vocab();
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let planner = ryo_plan::factory::new(
        parser,
        ryo_plan::pattern_lower::factory::new(
            ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
            Off,
        ),
        Off,
    );
    let caps = ProviderCapabilities {
        multi_valued_fields: MultiValuedFields::EMPTY | FieldCode(F_NAMES) | FieldCode(F_TARGETS),
        ..harness::test_caps()
    };
    planner
        .lower_with_capabilities(query.into(), &vocab, Count(8), caps)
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
