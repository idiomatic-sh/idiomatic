//! Executable kernel proofs for O(1) hash-indexed Keyed Descendant (`contains`) execution:
//! - `KeyedRoot` descendant join with `not exists parent delete` (`AncScope::Track` `anc_pool`) and `r.start < a.start`
//! - `KeyedNested` descendant join (`contains d: delete { targets: dn: name }`) with multi-valued & duplicate targets
//! - Re-entrant nested keyed descendants (`KeyedRoot`, `KeyedNested`, `CollectLast`, `ProbeAbsent`) and unkeyed parity
//! - Compile-time rejection of unsupported `FieldIndex` / token-target `EdgeKey::Equal` on `Navigation::Descendant`

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::concepts::vm_ir::ops::VmOp;
use super::super::concepts::vm_ir::schema::{AncScope, SibKeyMode};
use super::super::errors::DirectCompileError;
use super::super::interface::DirectMatchServicePort as _;
use super::super::schema::{FileContext, ScreenMode};
use super::harness::{
    DirectTestError, FixtureNode, QuietKit, TestPreorderWalk, make_exec, make_leaf_node, make_node,
    test_caps, test_fact_bytes,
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
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};

const K_MODULE: u16 = 1;
const K_IMPORT: u16 = 2;
const K_ALIAS: u16 = 3;
const K_DELETE: u16 = 4;
const K_NAME: u16 = 5;
const K_EXPR: u16 = 6;
const K_BLOCK: u16 = 7;
const F_NAMES: u16 = 1;
const F_TARGETS: u16 = 2;

mod round2_regressions;
mod round4_regressions;

struct DescTestProvider {
    nodes: Vec<FixtureNode>,
    static_names: Vec<Option<&'static str>>,
}

struct DescTestTree<'a>(&'a DescTestProvider);

impl SyntaxTreeServicePort for DescTestTree<'_> {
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
        out.extend_from_slice(&self.0.nodes[node].children);
    }
    fn field_children(&self, node: usize, field: FieldCode, out: &mut Vec<usize>) {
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
            return Ok(SyntaxValue::Text(CompactString::from(*name)));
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

struct DescTestSession<'a, C>(&'a DescTestProvider, &'a mut C);

impl<'a, C> From<(&'a DescTestProvider, &'a mut C, &'a mut ())> for DescTestSession<'a, C> {
    fn from((provider, consumer, ()): (&'a DescTestProvider, &'a mut C, &'a mut ())) -> Self {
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
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = DescTestSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> String {
        String::from("direct-match-keyed-descendant-provider")
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        test_caps()
    }
}

fn shape(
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

fn direct_edge(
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

fn static_name_key(sibling: usize, owner: usize) -> EdgeKey {
    EdgeKey::Equal {
        sibling: Count(sibling),
        owner: Count(owner),
        property: MatchProperty::Fact(SyntaxProperty::StaticName),
    }
}

fn static_name_join(other_slot: usize) -> StructuralTest {
    StructuralTest::Join {
        other_slot: Count(other_slot),
        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        comparison: Comparison::Equal,
    }
}

fn single_plan(root: StructuralMatch, conditions: Vec<MatchCondition>) -> MatchPlan {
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

fn run_plan(
    provider: &DescTestProvider,
    src: &[u8],
    plan: MatchPlan,
) -> Result<Vec<(u32, u32)>, DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let prog = compiler.compile_with_capabilities(&[], test_caps(), &[plan])?;
    let exec = make_exec(provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &prog,
            FileContext::from("desc_keyed.py"),
            ByteSlice::from(src),
            ScreenMode::Screened,
        )?
        .hits;
    let mut spans: Vec<(u32, u32)> = hits.iter().map(|hit| (hit.start.0, hit.end.0)).collect();
    spans.sort_unstable();
    Ok(spans)
}

fn import_alias_desc_edge() -> StructuralEdge {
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

fn build_keyed_root_plan(keyed: bool) -> MatchPlan {
    let name_tests = vec![
        static_name_join(0),
        StructuralTest::Join {
            other_slot: Count(0),
            other_prop: MatchProperty::Start,
            self_prop: MatchProperty::Start,
            comparison: Comparison::Less,
        },
    ];
    let not_parent_delete = direct_edge(
        Navigation::Parent,
        Seal::Absent,
        EdgeKey::Unkeyed,
        shape(K_DELETE, CaptureMode::Local, Vec::new(), Vec::new()),
    );
    let (r_key, r_cap) = if keyed {
        (static_name_key(1, 0), CaptureMode::Operand(Count(1)))
    } else {
        (EdgeKey::Unkeyed, CaptureMode::Local)
    };
    let name_edge = direct_edge(
        Navigation::Descendant,
        Seal::Exists,
        r_key,
        shape(K_NAME, r_cap, name_tests, vec![not_parent_delete]),
    );
    single_plan(
        shape(
            K_MODULE,
            CaptureMode::Local,
            Vec::new(),
            vec![import_alias_desc_edge(), name_edge],
        ),
        Vec::new(),
    )
}

#[test]
fn keyed_root_descendant_honors_parent_guard_and_dynamic_bound_with_unkeyed_parity()
-> Result<(), DirectTestError> {
    let src = b"del a;use b;imp a;imp b;imp c;use c;";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 36, vec![1, 3, 5, 7, 9, 11]),
            make_node(K_DELETE, 0, 0, 5, vec![2]),
            make_leaf_node(K_NAME, F_TARGETS, 4, 5, "a"),
            make_node(K_EXPR, 0, 6, 11, vec![4]),
            make_leaf_node(K_NAME, 0, 10, 11, "b"),
            make_node(K_IMPORT, 0, 12, 17, vec![6]),
            make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "a"),
            make_node(K_IMPORT, 0, 18, 23, vec![8]),
            make_leaf_node(K_ALIAS, F_NAMES, 22, 23, "b"),
            make_node(K_IMPORT, 0, 24, 29, vec![10]),
            make_leaf_node(K_ALIAS, F_NAMES, 28, 29, "c"),
            make_node(K_EXPR, 0, 30, 35, vec![12]),
            make_leaf_node(K_NAME, 0, 34, 35, "c"),
        ],
        static_names: vec![
            None,
            None,
            Some("a"),
            None,
            Some("b"),
            None,
            Some("a"),
            None,
            Some("b"),
            None,
            Some("c"),
            None,
            Some("c"),
        ],
    };
    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog =
        compiler.compile_with_capabilities(&[], test_caps(), &[build_keyed_root_plan(true)])?;
    assert!(keyed_prog.body.clauses[0].vm.ops.iter().any(|op| {
        matches!(
            op,
            VmOp::DescendantAxis(data)
                if matches!(data.key_mode, SibKeyMode::KeyedRoot { cacheable: AncScope::Track, .. })
                    && data.anc == AncScope::Track
        )
    }));
    let keyed_hits = run_plan(&provider, src, build_keyed_root_plan(true))?;
    let unkeyed_hits = run_plan(&provider, src, build_keyed_root_plan(false))?;
    assert_eq!(keyed_hits, vec![(22, 23)]);
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

fn build_keyed_nested_plan(keyed: bool) -> MatchPlan {
    let (d_key, dn_cap, dn_tests) = if keyed {
        (
            static_name_key(1, 0),
            CaptureMode::Operand(Count(1)),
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
            Vec::new(),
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
fn keyed_nested_descendant_handles_multi_target_and_duplicate_keys_with_parity()
-> Result<(), DirectTestError> {
    let src = b"imp x;imp y;imp z;del x,y;del y,y;";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 34, vec![1, 3, 5, 7, 10]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_IMPORT, 0, 6, 11, vec![4]),
            make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            make_node(K_IMPORT, 0, 12, 17, vec![6]),
            make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "z"),
            make_node(K_DELETE, 0, 18, 25, vec![8, 9]),
            make_leaf_node(K_NAME, F_TARGETS, 22, 23, "x"),
            make_leaf_node(K_NAME, F_TARGETS, 24, 25, "y"),
            make_node(K_DELETE, 0, 26, 33, vec![11, 12]),
            make_leaf_node(K_NAME, F_TARGETS, 30, 31, "y"),
            make_leaf_node(K_NAME, F_TARGETS, 32, 33, "y"),
        ],
        static_names: vec![
            None,
            None,
            Some("x"),
            None,
            Some("y"),
            None,
            Some("z"),
            None,
            Some("x"),
            Some("y"),
            None,
            Some("y"),
            Some("y"),
        ],
    };
    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog =
        compiler.compile_with_capabilities(&[], test_caps(), &[build_keyed_nested_plan(true)])?;
    assert!(keyed_prog.body.clauses[0].vm.ops.iter().any(|op| {
        matches!(
            op,
            VmOp::DescendantAxis(data)
                if matches!(data.key_mode, SibKeyMode::KeyedNested { cacheable: AncScope::Track, .. })
        )
    }));
    let keyed_hits = run_plan(&provider, src, build_keyed_nested_plan(true))?;
    let unkeyed_hits = run_plan(&provider, src, build_keyed_nested_plan(false))?;
    assert_eq!(keyed_hits, vec![(4, 5), (10, 11)]);
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

fn build_reentrant_plan(keyed: bool, outer_seal: Seal) -> MatchPlan {
    let inner_not_exists = direct_edge(
        Navigation::Descendant,
        Seal::Absent,
        if keyed {
            static_name_key(3, 1)
        } else {
            EdgeKey::Unkeyed
        },
        shape(
            K_NAME,
            if keyed {
                CaptureMode::Operand(Count(3))
            } else {
                CaptureMode::Local
            },
            vec![static_name_join(1)],
            vec![direct_edge(
                Navigation::Parent,
                Seal::Exists,
                EdgeKey::Unkeyed,
                shape(K_DELETE, CaptureMode::Local, Vec::new(), Vec::new()),
            )],
        ),
    );
    let inner_alias = direct_edge(
        Navigation::Descendant,
        Seal::Exists,
        EdgeKey::Unkeyed,
        shape(
            K_ALIAS,
            CaptureMode::Operand(Count(2)),
            if keyed {
                Vec::new()
            } else {
                vec![static_name_join(1)]
            },
            Vec::new(),
        ),
    );
    let root = shape(
        K_MODULE,
        CaptureMode::Local,
        Vec::new(),
        vec![
            direct_edge(
                Navigation::Field(FieldCode(F_NAMES)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                shape(
                    K_ALIAS,
                    CaptureMode::Operand(Count(1)),
                    Vec::new(),
                    Vec::new(),
                ),
            ),
            direct_edge(
                Navigation::Descendant,
                outer_seal,
                if keyed {
                    static_name_key(2, 1)
                } else {
                    EdgeKey::Unkeyed
                },
                shape(
                    K_BLOCK,
                    CaptureMode::Project,
                    Vec::new(),
                    vec![inner_alias, inner_not_exists],
                ),
            ),
        ],
    );
    let conds = if keyed {
        Vec::new()
    } else {
        vec![MatchCondition {
            left: MatchValue::Read(Count(2), MatchProperty::Fact(SyntaxProperty::StaticName)),
            comparison: Comparison::Equal,
            right: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
        }]
    };
    single_plan(root, conds)
}

#[test]
fn reentrant_nested_keyed_descendants_and_collect_last_match_unkeyed_parity()
-> Result<(), DirectTestError> {
    let src = b"a;b;{a;da};{a;xx};{b;bb};";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 25, vec![1, 2, 3, 8, 13]),
            make_leaf_node(K_ALIAS, F_NAMES, 0, 1, "a"),
            make_leaf_node(K_ALIAS, F_NAMES, 2, 3, "b"),
            make_node(K_BLOCK, 0, 4, 10, vec![4, 6]),
            make_node(K_EXPR, 0, 5, 6, vec![5]),
            make_leaf_node(K_ALIAS, F_TARGETS, 5, 6, "a"),
            make_node(K_DELETE, 0, 7, 9, vec![7]),
            make_leaf_node(K_NAME, F_TARGETS, 8, 9, "a"),
            make_node(K_BLOCK, 0, 11, 17, vec![9, 11]),
            make_node(K_EXPR, 0, 12, 13, vec![10]),
            make_leaf_node(K_ALIAS, F_TARGETS, 12, 13, "a"),
            make_node(K_EXPR, 0, 14, 16, vec![12]),
            make_leaf_node(K_NAME, F_TARGETS, 15, 16, "x"),
            make_node(K_BLOCK, 0, 18, 24, vec![14, 16]),
            make_node(K_EXPR, 0, 19, 20, vec![15]),
            make_leaf_node(K_ALIAS, F_TARGETS, 19, 20, "b"),
            make_node(K_EXPR, 0, 21, 23, vec![17]),
            make_leaf_node(K_NAME, F_TARGETS, 22, 23, "b"),
        ],
        static_names: vec![
            None,
            Some("a"),
            Some("b"),
            None,
            None,
            Some("a"),
            None,
            Some("a"),
            None,
            None,
            Some("a"),
            None,
            Some("x"),
            None,
            None,
            Some("b"),
            None,
            Some("b"),
        ],
    };
    for seal in [Seal::Exists, Seal::Last] {
        let keyed_hits = run_plan(&provider, src, build_reentrant_plan(true, seal))?;
        let unkeyed_hits = run_plan(&provider, src, build_reentrant_plan(false, seal))?;
        assert_eq!(keyed_hits, vec![(11, 17), (18, 24)]);
        assert_eq!(keyed_hits, unkeyed_hits);
    }
    Ok(())
}

#[test]
fn compiler_rejects_field_index_and_token_keyed_descendant_edges() {
    let compiler = compiler::factory::new(QuietKit);
    let make_invalid = |element: MatchElement, property: MatchProperty| {
        single_plan(
            shape(
                K_MODULE,
                CaptureMode::Project,
                Vec::new(),
                vec![direct_edge(
                    Navigation::Descendant,
                    Seal::Exists,
                    EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property,
                    },
                    StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element,
                        kinds: vec![KindBits(K_NAME)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                )],
            ),
            Vec::new(),
        )
    };
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                test_caps(),
                &[make_invalid(MatchElement::Node, MatchProperty::FieldIndex)]
            )
            .err(),
        Some(DirectCompileError::CyclicEdgeKey)
    );
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                test_caps(),
                &[make_invalid(MatchElement::Token, MatchProperty::Text)]
            )
            .err(),
        Some(DirectCompileError::CyclicEdgeKey)
    );
}
