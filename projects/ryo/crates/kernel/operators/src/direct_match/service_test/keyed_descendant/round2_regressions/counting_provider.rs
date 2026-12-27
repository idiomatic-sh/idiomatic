//! Counting test provider shared by Round-2 and Round-3 keyed descendant regression tests.

use super::super::super::harness::{FixtureNode, TestPreorderWalk, test_caps, test_fact_bytes};
use compact_str::CompactString;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts, NodeLookup,
    NodeOperator, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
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
        ryo_language::walk::concepts::syntax_tree::service::collect_span_tokens(
            self, node, selection, out,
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
    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<usize>) {}
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
    fn flow_region(&self, _entry: usize) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn with_fact_bytes<R>(
        &self,
        node: usize,
        property: SyntaxProperty,
        inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        test_fact_bytes(self, node, property, inspect)
    }
}

pub(super) struct CountingDescSession<'a, C>(&'a CountingDescProvider, &'a mut C);

impl<'a, C> From<(&'a CountingDescProvider, &'a mut C, &'a mut ())> for CountingDescSession<'a, C> {
    fn from((provider, consumer, ()): (&'a CountingDescProvider, &'a mut C, &'a mut ())) -> Self {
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
    fn provider_identity(&self) -> String {
        String::from("counting-desc-provider")
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        test_caps()
    }
}

pub(super) fn r2_13_vocab() -> ryo_relations::description::types::KindVocabulary {
    use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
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

pub(super) fn lower_r3_query(query: &str) -> ryo_plan::pattern_plan::types::MatchPlan {
    use super::super::{F_NAMES, F_TARGETS};
    use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
    let vocab = r2_13_vocab();
    let tokens = ryo_ryoql::query_tokens::factory::new(instrumentation::Off);
    let parser = ryo_ryoql::factory::new(
        tokens,
        ryo_ryoql::pattern::types::PatternLibrary::empty(),
        instrumentation::Off,
    );
    let planner = ryo_plan::factory::new(parser, instrumentation::Off);
    let caps = ProviderCapabilities {
        multi_valued_fields: ryo_relations::description::types::MultiValuedFields::EMPTY
            .with(FieldCode(F_NAMES))
            .with(FieldCode(F_TARGETS)),
        ..test_caps()
    };
    planner
        .lower_with_capabilities(query.into(), &vocab, ryo_language::Count(8), caps)
        .expect("query lowers cleanly")
}

pub(super) fn build_outer_bound_plan(keyed: bool) -> ryo_plan::pattern_plan::types::MatchPlan {
    use super::super::{
        F_TARGETS, K_DELETE, K_MODULE, K_NAME, direct_edge, import_alias_desc_edge, shape,
        single_plan, static_name_join, static_name_key,
    };
    use ryo_language::Count;
    use ryo_plan::pattern_plan::types::{
        CaptureMode, Comparison, EdgeKey, MatchProperty, Navigation, Seal, StructuralTest,
    };
    let (d_key, dn_cap, dn_tests) = if keyed {
        (
            static_name_key(1, 0),
            CaptureMode::KeyOnly(Count(1)),
            Vec::new(),
        )
    } else {
        (
            EdgeKey::Unkeyed,
            CaptureMode::Local,
            vec![static_name_join(0)],
        )
    };
    let del_edge = direct_edge(
        Navigation::Descendant,
        Seal::Exists,
        d_key,
        shape(
            K_DELETE,
            CaptureMode::Local,
            vec![StructuralTest::Join {
                other_slot: Count(0),
                other_prop: MatchProperty::Start,
                self_prop: MatchProperty::Start,
                comparison: Comparison::Greater,
            }],
            vec![direct_edge(
                Navigation::Field(FieldCode(F_TARGETS)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                shape(K_NAME, dn_cap, dn_tests, Vec::new()),
            )],
        ),
    );
    single_plan(
        shape(
            K_MODULE,
            CaptureMode::Local,
            Vec::new(),
            vec![import_alias_desc_edge(), del_edge],
        ),
        Vec::new(),
    )
}
