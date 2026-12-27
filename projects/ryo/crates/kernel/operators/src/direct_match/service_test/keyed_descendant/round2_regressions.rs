//! Round-2 adversarial kernel regression tests for keyed descendants & synthetic key slots:
//! - R2.03: Nested streaming keyed descendants never bypass an outer equality filter
//! - R2.04a: Outer-bound `KeyedNested` (`d.start > a.start`) caches its index ONCE in O(N)
//! - R2.04b: >8 simultaneously nested keyed descendants grow `DescKeyCache` cleanly
//! - R2.13: Synthetic `KeyOnly` slot preserves existential hit & window multiplicity

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_ir::ops::VmOp;
use super::super::super::concepts::vm_ir::schema::{AncScope, AxisExec, SibKeyMode};
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::{
    DirectTestError, FixtureNode, QuietKit, RecordingPolicy, TestPreorderWalk, make_exec,
    make_leaf_node, make_node, test_caps, test_fact_bytes,
};
use super::{
    DescTestProvider, F_NAMES, F_TARGETS, K_ALIAS, K_BLOCK, K_DELETE, K_EXPR, K_IMPORT, K_MODULE,
    K_NAME, direct_edge, import_alias_desc_edge, run_plan, shape, single_plan, static_name_join,
    static_name_key,
};
use compact_str::CompactString;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup, NodeOperator, SemanticEdge,
    SiblingEdges, SyntaxToken, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchCondition, MatchProperty, MatchValue, Navigation, Seal,
    StructuralTest,
};
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;
use std::cell::Cell;

struct CountingDescProvider {
    nodes: Vec<FixtureNode>,
    static_names: Vec<Option<String>>,
    children_calls: Cell<usize>,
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
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }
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

struct CountingDescSession<'a, C>(&'a CountingDescProvider, &'a mut C);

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

#[test]
fn r2_03_nested_streaming_keyed_descendants_enforce_outer_equality() -> Result<(), DirectTestError>
{
    // Codex R2.03 exact 4-part counterexample:
    // 1. Owner alias `a` with key "x" (slot 1)
    // 2. Descendant `d: block` with TWO candidate children `c: expr` keyed "x" (slot 0, emitted) and "y"
    // 3. Nested streaming keyed descendant `inner: name` under EACH child `c` with key "x" (slot 2)
    // 4. BOTH child (slot 0) and nested (slot 2) captures exported (`c.start < inner.start`),
    //    and inline equality on `c` stripped (relying strictly on outer `EdgeKey::Equal` verification).
    let build_nested_stream_plan = |keyed: bool| {
        let inner_desc = direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            if keyed {
                static_name_key(2, 1)
            } else {
                EdgeKey::Unkeyed
            },
            shape(
                K_NAME,
                CaptureMode::Operand(Count(2)),
                if keyed {
                    Vec::new()
                } else {
                    vec![static_name_join(1)]
                },
                Vec::new(),
            ),
        );
        let child_expr = direct_edge(
            Navigation::Child,
            Seal::Exists,
            EdgeKey::Unkeyed,
            shape(
                K_EXPR,
                CaptureMode::Project,
                if keyed {
                    Vec::new()
                } else {
                    vec![static_name_join(1)]
                },
                vec![inner_desc],
            ),
        );
        let outer_desc = direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            if keyed {
                static_name_key(0, 1)
            } else {
                EdgeKey::Unkeyed
            },
            shape(K_BLOCK, CaptureMode::Local, Vec::new(), vec![child_expr]),
        );
        let owner_alias = direct_edge(
            Navigation::Field(FieldCode(F_NAMES)),
            Seal::Exists,
            EdgeKey::Unkeyed,
            shape(
                K_ALIAS,
                CaptureMode::Operand(Count(1)),
                Vec::new(),
                Vec::new(),
            ),
        );
        single_plan(
            shape(
                K_MODULE,
                CaptureMode::Local,
                Vec::new(),
                vec![owner_alias, outer_desc],
            ),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Start),
                comparison: Comparison::Less,
                right: MatchValue::Read(Count(2), MatchProperty::Start),
            }],
        )
    };

    // Tree: module -> alias("x"), block -> [expr("x") -> name("x"), expr("y") -> name("x")]
    let src = b"x;{x(x);y(x);}";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 14, vec![1, 2]),
            make_leaf_node(K_ALIAS, F_NAMES, 0, 1, "x"),
            make_node(K_BLOCK, 0, 2, 14, vec![3, 5]),
            make_node(K_EXPR, 0, 3, 7, vec![4]), // child keyed "x" -> MUST match
            make_leaf_node(K_NAME, 0, 5, 6, "x"), // nested keyed "x"
            make_node(K_EXPR, 0, 8, 12, vec![6]), // child keyed "y" -> MUST NOT match!
            make_leaf_node(K_NAME, 0, 10, 11, "x"), // nested keyed "x"
        ],
        static_names: vec![
            None,
            Some("x"),
            None,
            Some("x"),
            Some("x"),
            Some("y"),
            Some("x"),
        ],
    };

    let keyed_hits = run_plan(&provider, src, build_nested_stream_plan(true))?;
    let unkeyed_hits = run_plan(&provider, src, build_nested_stream_plan(false))?;
    assert_eq!(
        keyed_hits,
        vec![(3, 7)],
        "R2.03: ONLY the 'x' child (3..7) must match; 'y' child (8..12) must be rejected"
    );
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

fn build_outer_bound_plan(keyed: bool) -> ryo_plan::pattern_plan::types::MatchPlan {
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

#[test]
fn r2_04_outer_bound_keyed_nested_descendant_builds_index_once_in_o_n()
-> Result<(), DirectTestError> {
    // R2.04: `contains imp { names: a }, contains d: delete { targets: dn where dn.static_name = a.static_name } where d.start > a.start`
    // With N=200 aliases and N=200 disjoint deletes, the index MUST be built ONCE (strictly O(N), not O(N^2)).
    const PAIR_COUNT: usize = 200;

    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog =
        compiler.compile_with_capabilities(&[], test_caps(), &[build_outer_bound_plan(true)])?;
    assert!(
        keyed_prog.body.clauses[0].vm.ops.iter().any(|op| {
            matches!(
                op,
                VmOp::DescendantAxis(data)
                    if matches!(
                        data.key_mode,
                        SibKeyMode::KeyedNested {
                            cacheable: AncScope::Track,
                            ..
                        }
                    )
            )
        }),
        "R2.04: outer-bound KeyedNested (d.start > a.start) must compile as strictly cacheable"
    );

    let mut nodes = vec![make_node(K_MODULE, 0, 0, 0, Vec::new())];
    let mut static_names: Vec<Option<String>> = vec![None];
    let mut top_children = Vec::with_capacity(PAIR_COUNT * 2);
    let mut pos = 0_u32;
    for idx in 0..PAIR_COUNT {
        let imp_idx = nodes.len();
        let alias_idx = imp_idx + 1;
        top_children.push(imp_idx);
        nodes.push(make_node(K_IMPORT, 0, pos, pos + 4, vec![alias_idx]));
        static_names.push(None);
        nodes.push(make_leaf_node(K_ALIAS, F_NAMES, pos + 2, pos + 4, "a"));
        static_names.push(Some(format!("a_{idx}")));
        pos += 5;
    }
    for idx in 0..PAIR_COUNT {
        let del_idx = nodes.len();
        let name_idx = del_idx + 1;
        top_children.push(del_idx);
        nodes.push(make_node(K_DELETE, 0, pos, pos + 4, vec![name_idx]));
        static_names.push(None);
        nodes.push(make_leaf_node(K_NAME, F_TARGETS, pos + 2, pos + 4, "d"));
        static_names.push(Some(format!("d_{idx}")));
        pos += 5;
    }
    nodes[0].facts.span.end = Offset(pos);
    nodes[0].children = top_children;
    let src = vec![b'x'; usize::try_from(pos).unwrap_or(0)];

    let provider = CountingDescProvider {
        nodes,
        static_names,
        children_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec.execute(
        &keyed_prog,
        FileContext::from("o_n.py"),
        ByteSlice::from(&*src),
    )?;
    assert!(
        hits.is_empty(),
        "all 200 aliases and 200 deletes are disjoint"
    );
    let calls = provider.children_calls.get();
    assert!(
        calls < 2_500,
        "R2.04: N=200 outer-bound KeyedNested must build index ONCE (expected <2500 children calls, got {calls}; O(N^2) would be >40,000)"
    );

    // Also verify exact span-order parity when deletes appear both before and after matching aliases.
    let parity_src = b"del a;imp a;imp b;del b;";
    let parity_provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 24, vec![1, 3, 5, 7]),
            make_node(K_DELETE, 0, 0, 5, vec![2]), // d.start=0 < a.start=10 -> must NOT match
            make_leaf_node(K_NAME, F_TARGETS, 4, 5, "a"),
            make_node(K_IMPORT, 0, 6, 11, vec![4]),
            make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "a"),
            make_node(K_IMPORT, 0, 12, 17, vec![6]),
            make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "b"),
            make_node(K_DELETE, 0, 18, 23, vec![8]), // d.start=18 > b.start=16 -> MUST match
            make_leaf_node(K_NAME, F_TARGETS, 22, 23, "b"),
        ],
        static_names: vec![
            None,
            None,
            Some("a"),
            None,
            Some("a"),
            None,
            Some("b"),
            None,
            Some("b"),
        ],
    };
    let keyed_parity = run_plan(&parity_provider, parity_src, build_outer_bound_plan(true))?;
    let unkeyed_parity = run_plan(&parity_provider, parity_src, build_outer_bound_plan(false))?;
    assert_eq!(keyed_parity, vec![(16, 17)]);
    assert_eq!(keyed_parity, unkeyed_parity);
    Ok(())
}

#[test]
fn r2_04_deeply_nested_keyed_descendants_grow_desc_cache_past_8_slots()
-> Result<(), DirectTestError> {
    // 10 nested keyed descendant levels (exceeding initial DESC_INDEX_SLOTS = 8):
    // Each level builds a keyed descendant index keyed off the previous level's inner-bound slot,
    // pinning all 10 slots simultaneously with `build_depth > 0` during recursive CollectKeys builds.
    const LEVELS: usize = 10;
    let mut inner_shape = shape(
        K_NAME,
        CaptureMode::Operand(Count(LEVELS)),
        Vec::new(),
        Vec::new(),
    );
    for level in (1..LEVELS).rev() {
        let child_desc = direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            static_name_key(level + 1, level),
            inner_shape,
        );
        inner_shape = shape(
            K_BLOCK,
            CaptureMode::Operand(Count(level)),
            Vec::new(),
            vec![child_desc],
        );
    }
    let root = shape(
        K_MODULE,
        CaptureMode::Local,
        Vec::new(),
        vec![
            direct_edge(
                Navigation::Field(FieldCode(F_NAMES)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                shape(K_ALIAS, CaptureMode::Project, Vec::new(), Vec::new()),
            ),
            direct_edge(
                Navigation::Descendant,
                Seal::Exists,
                static_name_key(1, 0),
                inner_shape,
            ),
        ],
    );

    let mut nodes = vec![make_node(K_MODULE, 0, 0, 20, vec![1, 2])];
    let mut static_names = vec![None, Some("k")];
    nodes.push(make_leaf_node(K_ALIAS, F_NAMES, 0, 1, "k"));
    for _ in 1..LEVELS {
        let idx = nodes.len();
        nodes.push(make_node(K_BLOCK, 0, 2, 18, vec![idx + 1]));
        static_names.push(Some("k"));
    }
    nodes.push(make_leaf_node(K_NAME, 0, 10, 11, "k"));
    static_names.push(Some("k"));

    let provider = DescTestProvider {
        nodes,
        static_names,
    };
    let hits = run_plan(
        &provider,
        b"k;{deep_nested_10_k}",
        single_plan(root, Vec::new()),
    )?;
    assert_eq!(
        hits,
        vec![(0, 1)],
        "R2.04: 10 simultaneously nested keyed descendants must grow DescKeyCache cleanly without failing"
    );
    Ok(())
}

fn r2_13_vocab() -> KindVocabulary {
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

#[test]
fn r2_13_synthetic_key_slot_preserves_existential_hit_and_window_multiplicity()
-> Result<(), DirectTestError> {
    // R2.13: An existential keyed descendant whose target has NO user captures (`CaptureMode::KeyOnly`)
    // MUST lower to `AxisExec::ProbeExists` (NOT `StreamExists`) even when a window function
    // (`count_in_file`) is present, so 5 matching deletes produce 1 hit & window count == 1 (NOT 5).
    let vocab = r2_13_vocab();
    let tokens = ryo_ryoql::query_tokens::factory::new(instrumentation::Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), instrumentation::Off);
    let planner = ryo_plan::factory::new(parser, instrumentation::Off);

    let query = "
        match s: module {
            contains imp: import { names: a: alias },
            contains d: delete { targets: dn: name where dn.static_name = a.static_name }
        } where count_in_file(a.static_name) = 1;
        emit a;
    ";
    let keyed_plan = planner
        .lower_with_capabilities(query.into(), &vocab, Count(8), test_caps())
        .expect("query lowers cleanly");
    assert!(
        matches!(
            keyed_plan.first.root.edges[1].target.edges[0]
                .target
                .capture,
            CaptureMode::KeyOnly(_)
        ),
        "R2.13: synthetic key slot on Local target must use CaptureMode::KeyOnly"
    );

    // Build an unkeyed control plan for exact parity comparison.
    let mut unkeyed_plan = keyed_plan.clone();
    unkeyed_plan.first.root.edges[1].key = EdgeKey::Unkeyed;
    unkeyed_plan.first.root.edges[1].target.edges[0]
        .target
        .capture = CaptureMode::Local;
    unkeyed_plan.first.root.edges[1].target.edges[0]
        .target
        .tests
        .push(static_name_join(0));

    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog =
        compiler.compile_with_capabilities(&[], test_caps(), std::slice::from_ref(&keyed_plan))?;
    assert!(
        keyed_prog.body.clauses[0].vm.ops.iter().any(|op| {
            matches!(
                op,
                VmOp::DescendantAxis(data)
                    if matches!(data.key_mode, SibKeyMode::KeyedNested { .. })
                        && data.exec == AxisExec::ProbeExists
            )
        }),
        "R2.13: existential keyed descendant with synthetic KeyOnly slot must compile to AxisExec::ProbeExists even with window functions"
    );

    // Tree with 1 alias("x") and 5 matching delete("x") statements.
    // If ProbeExists erroneously became StreamExists, count_in_file(a.static_name) would be 5 != 1 (0 hits!).
    let src = b"imp x;del x;del x;del x;del x;del x;";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 36, vec![1, 3, 5, 7, 9, 11]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_DELETE, 0, 6, 11, vec![4]),
            make_leaf_node(K_NAME, F_TARGETS, 10, 11, "x"),
            make_node(K_DELETE, 0, 12, 17, vec![6]),
            make_leaf_node(K_NAME, F_TARGETS, 16, 17, "x"),
            make_node(K_DELETE, 0, 18, 23, vec![8]),
            make_leaf_node(K_NAME, F_TARGETS, 22, 23, "x"),
            make_node(K_DELETE, 0, 24, 29, vec![10]),
            make_leaf_node(K_NAME, F_TARGETS, 28, 29, "x"),
            make_node(K_DELETE, 0, 30, 35, vec![12]),
            make_leaf_node(K_NAME, F_TARGETS, 34, 35, "x"),
        ],
        static_names: vec![
            None,
            None,
            Some("x"),
            None,
            Some("x"),
            None,
            Some("x"),
            None,
            Some("x"),
            None,
            Some("x"),
            None,
            Some("x"),
        ],
    };

    let keyed_hits = run_plan(&provider, src, keyed_plan)?;
    let unkeyed_hits = run_plan(&provider, src, unkeyed_plan)?;
    assert_eq!(
        keyed_hits,
        vec![(4, 5)],
        "R2.13: window count_in_file(a.static_name) must equal 1 (NOT 5) and emit exactly 1 hit"
    );
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

#[test]
fn r2_04_nested_contains_shared_outer_where_key_is_acyclic_and_cacheable()
-> Result<(), DirectTestError> {
    // Regression for Python Ruff B020 / Go Revive range-val-in-closure:
    // An outer `contains block { contains n: name }` sharing a top-level `where a.static_name = n.static_name`
    // must infer `EdgeKey::Equal` on the outer `contains` WITHOUT redundantly keying the inner `contains`
    // on the same outer slot (which would break outer-invariant `CollectKeys` caching and trigger `CyclicEdgeKey`).
    let vocab = r2_13_vocab();
    let tokens = ryo_ryoql::query_tokens::factory::new(instrumentation::Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), instrumentation::Off);
    let planner = ryo_plan::factory::new(parser, instrumentation::Off);

    let query = "
        match s: module {
            contains imp: import { names: a: alias },
            contains block {
                contains n: name
            }
        } where a.static_name = n.static_name;
        emit a;
    ";
    let caps = ProviderCapabilities {
        multi_valued_fields: ryo_relations::description::types::MultiValuedFields::EMPTY
            .with(FieldCode(F_NAMES))
            .with(FieldCode(F_TARGETS)),
        ..test_caps()
    };
    let plan = planner
        .lower_with_capabilities(query.into(), &vocab, Count(8), caps)
        .expect("nested contains with shared outer where must lower cleanly");
    assert!(
        matches!(plan.first.root.edges[1].key, EdgeKey::Equal { .. }),
        "outer contains should infer KeyedNested EdgeKey::Equal"
    );
    assert_eq!(
        plan.first.root.edges[1].target.edges[0].key,
        EdgeKey::Unkeyed,
        "inner contains binding the outer KeyedNested sibling must remain Unkeyed to keep outer CollectKeys cacheable"
    );

    let src = b"imp x;imp y;{x}";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 15, vec![1, 3, 5]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_IMPORT, 0, 6, 11, vec![4]),
            make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            make_node(K_BLOCK, 0, 12, 15, vec![6]),
            make_leaf_node(K_NAME, 0, 13, 14, "x"),
        ],
        static_names: vec![None, None, Some("x"), None, Some("y"), None, Some("x")],
    };
    let hits = run_plan(&provider, src, plan)?;
    assert_eq!(
        hits,
        vec![(4, 5)],
        "only alias `x` matches nested `contains block {{ contains n: name }}`"
    );
    Ok(())
}
