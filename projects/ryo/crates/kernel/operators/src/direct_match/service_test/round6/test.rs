//! Round 6 executable kernel regression proofs:
//! - Mixed-field `field_index` ordinals (`[other(field 2), call(field 1), call(field 1)]` = 0 false positives)
//! - Correlated keyed sibling index cacheability with outer-dependent `StructuralTest::Join`
//! - Nested keyed sibling execution inside outer `CollectKeys` preserving outer matches

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, QuietKit, TestPreorderWalk,
};
use instrumentation::Off;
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
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralMatch, StructuralTest,
};

struct Round6Provider {
    nodes: Vec<FixtureNode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Round6NodeId(usize);

struct Round6Tree<'a>(&'a Round6Provider);

impl SyntaxTreeServicePort for Round6Tree<'_> {
    type Node = Round6NodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        Round6NodeId(0)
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
                .map(Round6NodeId),
        );
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(Round6NodeId(child));
            }
        }
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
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

struct Round6Session<'a, C>(&'a Round6Provider, &'a mut C);

impl<'a, C> From<(&'a Round6Provider, TreeSessionContext<'a, C, ()>)> for Round6Session<'a, C> {
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a Round6Provider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for Round6Session<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = Round6Tree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for Round6Provider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = Round6Session<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-round6-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}

fn mixed_field_after_plan(target_kind: u16, seal: Seal) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::FieldIndex,
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(target_kind)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

/// R6-01: `[other(field 2), call(field 1), call(field 1)]` with `by field_index` MUST produce
/// 0 false positives between the two `call` siblings (per-field ordinals are 0 and 1, not 1 and 2).
#[test]
fn r6_mixed_field_ordinals_produce_zero_false_positives_by_field_index()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    // Source: "o();a();b();"
    // other(kind 4, field 2) = 0..3, call_a(kind 2, field 1) = 4..7, call_b(kind 2, field 1) = 8..11
    let src = b"o();a();b();";
    let provider = Round6Provider {
        nodes: vec![
            harness::make_node(1, 0, 0, 12, vec![1, 2, 3]),
            harness::make_leaf_node(4, 2, 0, 3, "o()"),
            harness::make_leaf_node(2, 1, 4, 7, "a()"),
            harness::make_leaf_node(2, 1, 8, 11, "b()"),
        ],
    };

    let prog = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[mixed_field_after_plan(2, Seal::Last)],
    )?;
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("mixed_fi.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    assert!(
        hits.is_empty(),
        "calls at field-1 ordinals 0 and 1 must NOT match each other by field_index"
    );

    // Positive control: `call_a` (field 1, ordinal 0) matches `other` (field 2, ordinal 0),
    // while `call_b` (field 1, ordinal 1) does NOT match `other` (ordinal 0).
    let cross_prog = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[mixed_field_after_plan(4, Seal::Exists)],
    )?;
    let cross_hits = exec
        .execute(
            &cross_prog,
            FileContext::from("mixed_fi_pos.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    assert_eq!(
        cross_hits.len(),
        1,
        "only call_a (ordinal 0) matches other (ordinal 0)"
    );
    assert_eq!(cross_hits[0].start, Offset(4));
    assert_eq!(cross_hits[0].end, Offset(7));
    Ok(())
}

fn correlated_outer_join_plan() -> MatchPlan {
    let field_edge =
        |field: u16, kind: u16, tests: Vec<StructuralTest>, capture: CaptureMode| StructuralEdge {
            navigation: Navigation::Field(FieldCode(field)),
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(kind)],
                tests,
                edges: Vec::new(),
                capture,
            },
        };
    let outer_join = StructuralTest::Join {
        other_slot: Count(2),
        other_prop: MatchProperty::Text,
        self_prop: MatchProperty::Text,
        comparison: Comparison::Equal,
    };
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    field_edge(1, 4, Vec::new(), CaptureMode::Operand(Count(1))),
                    field_edge(2, 3, Vec::new(), CaptureMode::Operand(Count(2))),
                    StructuralEdge {
                        navigation: Navigation::After,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(3),
                            owner: Count(1),
                            property: MatchProperty::Text,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: Vec::new(),
                            edges: vec![
                                field_edge(2, 3, vec![outer_join], CaptureMode::Local),
                                field_edge(1, 4, Vec::new(), CaptureMode::Operand(Count(3))),
                            ],
                            capture: CaptureMode::Local,
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

/// R6-02: Correlated keyed sibling edge with an outer-dependent `StructuralTest::Join` inside
/// the target subtree must NOT cache the index built for owner `"a"` and poison owner `"b"`.
#[test]
fn r6_correlated_keyed_sibling_index_is_uncached_for_outer_join() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    // item_0 (0..3): key="k"(f1), tag="b"(f2); owner_a (4..7): "k","a"; owner_b (8..11): "k","b".
    let src = b"k:b;k:a;k:b;";
    let provider = Round6Provider {
        nodes: vec![
            harness::make_node(1, 0, 0, 12, vec![1, 4, 7]),
            harness::make_node(2, 0, 0, 3, vec![2, 3]),
            harness::make_leaf_node(4, 1, 0, 1, "k"),
            harness::make_leaf_node(3, 2, 2, 3, "b"),
            harness::make_node(2, 0, 4, 7, vec![5, 6]),
            harness::make_leaf_node(4, 1, 4, 5, "k"),
            harness::make_leaf_node(3, 2, 6, 7, "a"),
            harness::make_node(2, 0, 8, 11, vec![8, 9]),
            harness::make_leaf_node(4, 1, 8, 9, "k"),
            harness::make_leaf_node(3, 2, 10, 11, "b"),
        ],
    };
    let prog = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[correlated_outer_join_plan()],
    )?;
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("correlated_keyed.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    assert_eq!(
        hits.len(),
        1,
        "owner_b must match item_0 without being poisoned by owner_a's correlated index"
    );
    assert_eq!(hits[0].start, Offset(8));
    assert_eq!(hits[0].end, Offset(11));
    Ok(())
}

fn nested_keyed_collect_keys_plan() -> MatchPlan {
    let inner_before = StructuralEdge {
        navigation: Navigation::Before,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Equal {
            sibling: Count(4),
            owner: Count(3),
            property: MatchProperty::Text,
        },
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(5)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Operand(Count(4)),
        },
    };
    let key_field = |slot: usize| StructuralEdge {
        navigation: Navigation::Field(FieldCode(1)),
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(4)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Operand(Count(slot)),
        },
    };
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    key_field(1),
                    StructuralEdge {
                        navigation: Navigation::After,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(2),
                            owner: Count(1),
                            property: MatchProperty::Text,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: Vec::new(),
                            edges: vec![
                                StructuralEdge {
                                    navigation: Navigation::Child,
                                    through: EdgePath::Direct,
                                    seal: Seal::Exists,
                                    key: EdgeKey::Unkeyed,
                                    target: StructuralMatch {
                                        line_spatial: LineSpatialFilter::Any,
                                        element: MatchElement::Node,
                                        kinds: vec![KindBits(5)],
                                        tests: Vec::new(),
                                        edges: vec![inner_before],
                                        capture: CaptureMode::Operand(Count(3)),
                                    },
                                },
                                key_field(2),
                            ],
                            capture: CaptureMode::Local,
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

/// R6-03: Nested keyed sibling edge executed inside an outer `KeyedNested` `CollectKeys` build
/// must NOT corrupt the outer index slot selection or lose outer matches.
#[test]
fn r6_nested_keyed_sibling_inside_outer_collect_keys_preserves_outer_matches()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    // outer_0 (0..6): k="x"(f1), inner="m","m"(f2); outer_1 (7..13): k="x"(f1), inner="n","n"(f2).
    let src = b"x(m,m);x(n,n);";
    let provider = Round6Provider {
        nodes: vec![
            harness::make_node(1, 0, 0, 14, vec![1, 5]),
            harness::make_node(2, 0, 0, 6, vec![2, 3, 4]),
            harness::make_leaf_node(4, 1, 0, 1, "x"),
            harness::make_leaf_node(5, 2, 2, 3, "m"),
            harness::make_leaf_node(5, 2, 4, 5, "m"),
            harness::make_node(2, 0, 7, 13, vec![6, 7, 8]),
            harness::make_leaf_node(4, 1, 7, 8, "x"),
            harness::make_leaf_node(5, 2, 9, 10, "n"),
            harness::make_leaf_node(5, 2, 11, 12, "n"),
        ],
    };
    let prog = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[nested_keyed_collect_keys_plan()],
    )?;
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("nested_keyed.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    assert_eq!(
        hits.len(),
        1,
        "nested keyed sibling inside outer CollectKeys must not corrupt outer index or lose outer_1 match"
    );
    assert_eq!(hits[0].start, Offset(7));
    assert_eq!(hits[0].end, Offset(13));
    Ok(())
}
