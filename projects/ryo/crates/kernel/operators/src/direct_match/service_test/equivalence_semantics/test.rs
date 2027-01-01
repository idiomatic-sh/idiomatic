//! Codex Round 1 semantic predicate equivalence tests:
//! 1. `through(...)` navigation cardinality (`exists`, `not exists`, `count = N`, `count > N`) for `Through` and `ThroughAny`.
//! 2. Normalized numeric literals (`SyntaxProperty::NumericOrder` equality, ordering, and keyed sibling joins).

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{DirectHit, FileContext};
use super::super::equivalence_semantics_edges::fixtures as edges_fixtures;
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, FixtureProvider, QuietKit, TestPreorderWalk,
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
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    BoundWrapperBranch, BoundWrapperField, CaptureMode, Comparison, EdgeKey, EdgePath,
    EmissionPolicy, MatchClause, MatchCondition, MatchElement, MatchExtent, MatchPlan,
    MatchProperty, MatchValue, Navigation, Seal, StructuralEdge, StructuralFactValue,
    StructuralTest, Wrapper,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::cell::Cell;

fn through_cardinality_provider() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            harness::make_node(10, 0, 0, 11, vec![1, 6, 15]),
            // Container A (1): direct leaf(5), WrapperA(2).f2 -> WrapperA(2).f2 -> leaf(5).
            harness::make_node(1, 0, 0, 1, vec![2, 3]),
            harness::make_node(5, 1, 0, 1, Vec::new()),
            harness::make_node(2, 1, 0, 1, vec![4]),
            harness::make_node(2, 2, 0, 1, vec![5]),
            harness::make_node(5, 2, 0, 1, Vec::new()),
            // Container B (6): WrapperA, WrapperB("unwrap"), WrapperA->WrapperB("unwrap"), WrapperB("keep").
            harness::make_node(1, 0, 2, 3, vec![7, 9, 11, 14]),
            harness::make_node(2, 1, 2, 3, vec![8]),
            harness::make_node(5, 2, 2, 3, Vec::new()),
            harness::make_node(3, 1, 0, 6, vec![10]),
            harness::make_node(5, 3, 2, 3, Vec::new()),
            harness::make_node(2, 1, 2, 3, vec![12]),
            harness::make_node(3, 2, 0, 6, vec![13]),
            harness::make_node(5, 3, 2, 3, Vec::new()),
            harness::make_node(3, 1, 7, 11, vec![17]),
            // Container C (15): WrapperA -> kind(6) (no matching kind 5 leaf).
            harness::make_node(1, 0, 4, 5, vec![16]),
            harness::make_node(2, 1, 4, 5, vec![18]),
            harness::make_node(5, 3, 7, 11, Vec::new()),
            harness::make_node(6, 2, 4, 5, Vec::new()),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

#[test]
fn through_and_through_any_navigation_cardinality_seals() -> Result<(), DirectTestError> {
    let src = b"unwrap keep";
    let provider = through_cardinality_provider();
    let single_through = EdgePath::Through(Wrapper {
        kind: KindBits(2),
        field: FieldCode(2),
    });
    let multi_through = EdgePath::ThroughAny(vec![
        BoundWrapperBranch {
            kind: KindBits(2),
            field: BoundWrapperField::Field(FieldCode(2)),
            tests: Vec::new(),
        },
        BoundWrapperBranch {
            kind: KindBits(3),
            field: BoundWrapperField::Field(FieldCode(3)),
            tests: vec![StructuralTest::Source(WordText::from("unwrap"))],
        },
    ]);
    let make_plan = |through: EdgePath, seal: Seal| {
        edges_fixtures::single_clause_match(
            edges_fixtures::shape_with(
                MatchElement::Node,
                1,
                Vec::new(),
                vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)),
                    through,
                    seal,
                    key: EdgeKey::Unkeyed,
                    target: edges_fixtures::shape_with(
                        MatchElement::Node,
                        5,
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Local,
                    ),
                }],
                CaptureMode::Project,
            ),
            Vec::new(),
        )
    };
    let plans = vec![
        make_plan(single_through.clone(), Seal::Exists),
        make_plan(single_through.clone(), Seal::Absent),
        make_plan(single_through.clone(), Seal::Count(Count(2))),
        make_plan(single_through, Seal::MoreThan(Count(1))),
        make_plan(multi_through.clone(), Seal::Exists),
        make_plan(multi_through.clone(), Seal::Absent),
        make_plan(multi_through.clone(), Seal::Count(Count(3))),
        make_plan(multi_through, Seal::MoreThan(Count(2))),
    ];
    let hits = harness::run_fixture_plans(&provider, &[], &plans, "through.rs", src)?;
    let rule_spans = |rule_idx: usize| -> Vec<(u32, u32)> {
        hits.iter()
            .filter(|hit| hit.rule.0 == rule_idx)
            .map(|hit| (hit.start.0, hit.end.0))
            .collect()
    };
    assert_eq!(rule_spans(0), vec![(0, 1), (2, 3)]);
    assert_eq!(rule_spans(1), vec![(4, 5)]);
    assert_eq!(rule_spans(2), vec![(0, 1)]);
    assert_eq!(rule_spans(3), vec![(0, 1)]);
    assert_eq!(rule_spans(4), vec![(0, 1), (2, 3)]);
    assert_eq!(rule_spans(5), vec![(4, 5)]);
    assert_eq!(rule_spans(6), vec![(2, 3)]);
    assert_eq!(rule_spans(7), vec![(2, 3)]);
    Ok(())
}

/// Minimal provider exposing `SyntaxProperty::NumericOrder` alongside standard fixture nodes.
struct NumericOrderProvider {
    nodes: Vec<FixtureNode>,
    order_keys: Vec<Option<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct NumericOrderNodeId(usize);

struct NumericOrderTree<'a>(&'a NumericOrderProvider);

impl SyntaxTreeServicePort for NumericOrderTree<'_> {
    type Node = NumericOrderNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        NumericOrderNodeId(0)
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
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        out.0.extend(
            self.0.nodes[node.0]
                .children
                .iter()
                .copied()
                .map(NumericOrderNodeId),
        );
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(NumericOrderNodeId(child));
            }
        }
    }
    fn tokens(&self, _node: Self::Node, _sel: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::NumericOrder {
            return Ok(self.0.order_keys[node.0]
                .as_ref()
                .map_or(SyntaxValue::Absent, |key| {
                    SyntaxValue::Text(key.as_str().into())
                }));
        }
        Ok(SyntaxValue::Absent)
    }
    fn token_fact(
        &self,
        _owner: Self::Node,
        _tok: SyntaxToken,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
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
        out: &mut SyntaxTokenList,
    ) {
        TokenCollectorServicePort::collect_span_tokens(
            &token_collector_factory::new(Off, self),
            node,
            selection,
            out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        TokenCollectorServicePort::collect_file_tokens(
            &token_collector_factory::new(Off, self),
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

struct NumericOrderSession<'a, C>(&'a NumericOrderProvider, &'a mut C);

impl<'a, C> From<(&'a NumericOrderProvider, TreeSessionContext<'a, C, ()>)>
    for NumericOrderSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a NumericOrderProvider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for NumericOrderSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = NumericOrderTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for NumericOrderProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = NumericOrderSession<'a, C>
    where
        Self: 'a;
    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-numeric-order-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}

fn run_numeric_plans(
    provider: &NumericOrderProvider,
    plans: &[MatchPlan],
    src: &[u8],
) -> Result<Vec<DirectHit>, DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], harness::test_caps(), plans)?;
    let mut exec = harness::make_exec(provider);
    Ok(exec
        .execute(&program, FileContext::from("nums.py"), ByteSlice::from(src))?
        .hits)
}

fn build_numeric_order_plans(key_1000: &str) -> [MatchPlan; 2] {
    let op_node = || {
        edges_fixtures::shape_with(
            MatchElement::Node,
            2,
            Vec::new(),
            Vec::new(),
            CaptureMode::Operand(Count(1)),
        )
    };
    let rule_keyed_dup = MatchPlan {
        first: MatchClause {
            root: edges_fixtures::shape_with(
                MatchElement::Node,
                2,
                Vec::new(),
                vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Last,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::Fact(SyntaxProperty::NumericOrder),
                    },
                    target: op_node(),
                }],
                CaptureMode::Project,
            ),
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Span(Count(1)),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let rule_ordered = edges_fixtures::single_clause_match(
        edges_fixtures::shape_with(
            MatchElement::Node,
            2,
            vec![StructuralTest::Fact {
                property: SyntaxProperty::NumericOrder,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from(key_1000.to_owned())),
            }],
            vec![StructuralEdge {
                navigation: Navigation::Prev,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: op_node(),
            }],
            CaptureMode::Project,
        ),
        vec![MatchCondition {
            left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::NumericOrder)),
            comparison: Comparison::Less,
            right: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::NumericOrder)),
        }],
    );
    [rule_keyed_dup, rule_ordered]
}

#[test]
fn normalized_numeric_order_supports_equality_ordering_and_keyed_sibling_joins()
-> Result<(), DirectTestError> {
    let src = b"-16, 0x10, 1_000, 16, 1000";
    let key_neg16 = "i0fffffffffffffffffffffffffffffff0";
    let key_16 = "i100000000000000000000000000000010";
    let key_1000 = "i1000000000000000000000000000003e8";
    let provider = NumericOrderProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 26, vec![1, 2, 3, 4, 5]),
            harness::make_leaf_node(2, 1, 0, 3, "-16"),
            harness::make_leaf_node(2, 1, 5, 9, "0x10"),
            harness::make_leaf_node(2, 1, 11, 16, "1_000"),
            harness::make_leaf_node(2, 1, 18, 20, "16"),
            harness::make_leaf_node(2, 1, 22, 26, "1000"),
        ],
        order_keys: vec![
            None,
            Some(key_neg16.to_owned()),
            Some(key_16.to_owned()),
            Some(key_1000.to_owned()),
            Some(key_16.to_owned()),
            Some(key_1000.to_owned()),
        ],
    };

    let plans = build_numeric_order_plans(key_1000);
    let hits = run_numeric_plans(&provider, &plans, src)?;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 5, 20), (0, 11, 26), (1, 11, 16), (1, 22, 26)]);
    Ok(())
}
