//! Operator spelling, source-set membership, keyed `After` joins, and disjunctive `or_groups` tests.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{DirectHit, FileContext};
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, FixtureProvider, QuietKit, TestPreorderWalk,
};
use instrumentation::Off;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::{ByteSlice, FixedNames};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask;
use ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FieldChild, FileSemanticSummary, NodeFacts, NodeLookup, NodeOperator,
    OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken,
    TokenSelection,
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
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    OrBranches, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;

#[test]
fn op_spelling_and_source_one_of_execute_without_token_scans() -> Result<(), DirectTestError> {
    let provider = FixtureProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode::NO_FIELD,
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(6),
                    },
                },
                children: vec![1, 2],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(3),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(2),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(3),
                        end: Offset(6),
                    },
                },
                children: vec![],
                fact_name: None,
                fact_number: None,
            },
        ],
        tokens: vec![],
        comments: vec![],
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let set_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![
                    StructuralTest::SourceOneOf(vec![
                        WordText::from("foo".to_owned()),
                        WordText::from("bar".to_owned()),
                    ]),
                    StructuralTest::ExcludeSourceOneOf(vec![WordText::from("bar".to_owned())]),
                ],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::In,
                right: MatchValue::ByteSet(vec![
                    WordText::from("foo".to_owned()),
                    WordText::from("baz".to_owned()),
                ]),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let hits = harness::run_fixture_plans(&provider, &[], &[set_plan], "x.ts", b"foobar")?;
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (0, 3));
    assert_eq!(provider.fact_calls.get(), 0);
    Ok(())
}

/// Fixture tree exposing explicit `NodeOperator` spans and counting `tokens()` invocations.
struct OpProvider {
    nodes: Vec<FixtureNode>,
    operators: Vec<NodeOperator>,
    token_calls: Cell<usize>,
}

struct OpTree<'a>(&'a OpProvider);

impl SyntaxTreeServicePort for OpTree<'_> {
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
    fn operator(&self, node: usize) -> NodeOperator {
        self.0.operators[node]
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
    fn tokens(&self, _node: usize, _sel: TokenSelection, _out: &mut Vec<SyntaxToken>) {
        self.0.token_calls.set(self.0.token_calls.get() + 1);
    }
    fn fact(&self, node: usize, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName {
            Ok(self.0.nodes[node]
                .fact_name
                .as_ref()
                .map_or(SyntaxValue::Absent, |name| {
                    SyntaxValue::Text(name.as_str().into())
                }))
        } else if property == SyntaxProperty::NumericValue {
            Ok(self.0.nodes[node]
                .fact_number
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into())))
        } else {
            Ok(SyntaxValue::Absent)
        }
    }
    fn token_fact(
        &self,
        _owner: usize,
        _tok: SyntaxToken,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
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
        out: &mut Vec<SyntaxToken>,
    ) {
        TokenCollectorServicePort::collect_span_tokens(
            &token_collector_factory::new(Off, self),
            node,
            selection,
            out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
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

struct OpSession<'a, C>(&'a OpProvider, &'a mut C);

impl<'a, C> From<(&'a OpProvider, TreeSessionContext<'a, C, ()>)> for OpSession<'a, C> {
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a OpProvider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for OpSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = OpTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for OpProvider {
    type Storage = ();
    type Session<'a, C>
        = OpSession<'a, C>
    where
        Self: 'a,
        C: TreeConsumerServicePort + 'a;
    fn storage(&self) {}
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-op-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            roots: Vec::new(),
            kinds: WalkKinds(Vec::new()),
            fields: FieldNames(Vec::new()),
            fixed: FixedNames(Vec::new()),
            node_kinds: Count(8),
            grammar: Vec::new(),
        }
    }
    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}

/// Build the 3-sibling operator/key test fixture (`"a&&b;c||d;a&&e;"`).
fn make_op_provider() -> OpProvider {
    let mk_node = |start: u32, end: u32, name: &str, num: i64| FixtureNode {
        facts: NodeFacts {
            kind: KindBits(2),
            field: FieldCode(1),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset(start),
                end: Offset(end),
            },
        },
        children: vec![],
        fact_name: Some(name.to_owned()),
        fact_number: Some(num),
    };
    let mk_op = |start: u32, end: u32| NodeOperator::Present {
        kind: KindBits(10),
        field: FieldCode(2),
        span: ByteSpan {
            start: Offset(start),
            end: Offset(end),
        },
    };
    OpProvider {
        nodes: vec![
            FixtureNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode::NO_FIELD,
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(15),
                    },
                },
                children: vec![1, 2, 3],
                fact_name: None,
                fact_number: None,
            },
            mk_node(0, 4, "x", 1),
            mk_node(5, 9, "y", 2),
            mk_node(10, 14, "x", 3),
        ],
        operators: vec![
            NodeOperator::Absent,
            mk_op(1, 3),
            mk_op(6, 8),
            mk_op(11, 13),
        ],
        token_calls: Cell::new(0),
    }
}

/// Execute plans against `provider` on `"a&&b;c||d;a&&e;"`.
fn run_op_plans(
    provider: &OpProvider,
    plans: &[MatchPlan],
) -> Result<Vec<DirectHit>, DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], harness::test_caps(), plans)?;
    let mut exec = harness::make_exec(provider);
    Ok(exec
        .execute(
            &program,
            FileContext::from("op.ts"),
            ByteSlice::from(b"a&&b;c||d;a&&e;".as_slice()),
        )?
        .hits)
}

#[test]
fn op_spelling_and_not_in_execute_soundly() -> Result<(), DirectTestError> {
    let provider = make_op_provider();

    let op_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![
                    StructuralTest::OpSpelling(vec![
                        WordText::from("&&".to_owned()),
                        WordText::from("||".to_owned()),
                    ]),
                    StructuralTest::ExcludeOpSpelling(vec![WordText::from("||".to_owned())]),
                ],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::NotIn,
                right: MatchValue::ByteSet(vec![WordText::from("a&&e".to_owned())]),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let op_hits = run_op_plans(&provider, &[op_plan])?;
    assert_eq!(op_hits.len(), 1);
    assert_eq!((op_hits[0].start.0, op_hits[0].end.0), (0, 4));
    assert_eq!(provider.token_calls.get(), 0);

    let impossible_op = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![
                    StructuralTest::OpSpelling(vec![WordText::from("&&".to_owned())]),
                    StructuralTest::OpSpelling(vec![WordText::from("||".to_owned())]),
                ],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert_eq!(run_op_plans(&provider, &[impossible_op])?.len(), 0);
    Ok(())
}

#[test]
fn edge_key_and_or_groups_execute_soundly() -> Result<(), DirectTestError> {
    let provider = make_op_provider();

    let keyed_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::Fact(SyntaxProperty::StaticName),
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let keyed_hits = run_op_plans(&provider, &[keyed_plan])?;
    assert_eq!(keyed_hits.len(), 1);
    assert_eq!((keyed_hits[0].start.0, keyed_hits[0].end.0), (10, 14));

    let disj_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![OrBranches(vec![
                vec![MatchCondition {
                    left: MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::NumericValue),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                }],
                vec![MatchCondition {
                    left: MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::NumericValue),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(3_i64.into()),
                }],
            ])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let disj_hits = run_op_plans(&provider, &[disj_plan])?;
    assert_eq!(disj_hits.len(), 2);
    assert_eq!((disj_hits[0].start.0, disj_hits[0].end.0), (0, 4));
    assert_eq!((disj_hits[1].start.0, disj_hits[1].end.0), (10, 14));
    Ok(())
}
