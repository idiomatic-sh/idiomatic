//! Round 4 executable regression proofs for R4-P0-03 (trie repeated-field reset) and R4-P0-05 (keyed `FloatOrder`).

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_trie::schema::TrieNode;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{DirectProgram, FileContext};
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, QuietKit, TestPreorderWalk,
};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FloatPrecision, FlowRegion, RawComment, SyntaxValue,
};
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
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge, StructuralMatch,
    StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use std::cell::Cell;

/// Custom test provider supporting traversal counting (R4-P0-03) and `FloatOrder` facts (R4-P0-05).
struct Round4Provider {
    nodes: Vec<FixtureNode>,
    floats: Vec<Option<(String, FloatPrecision)>>,
    node_visits: Cell<usize>,
    field_children_calls: Cell<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Round4NodeId(usize);

struct Round4Tree<'a>(&'a Round4Provider);

impl SyntaxTreeServicePort for Round4Tree<'_> {
    type Node = Round4NodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        Round4NodeId(0)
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
        self.0.node_visits.set(self.0.node_visits.get() + 1);
        self.0.nodes[node.0].facts
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.0.node_visits.set(self.0.node_visits.get() + 1);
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
                .map(Round4NodeId),
        );
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        self.0
            .field_children_calls
            .set(self.0.field_children_calls.get() + 1);
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(Round4NodeId(child));
            }
        }
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::NumericOrder
            && let Some(Some((key, prec))) = self.0.floats.get(node.0)
        {
            return Ok(SyntaxValue::FloatOrder {
                key: key.clone(),
                precision: prec.clone(),
            });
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

struct Round4Session<'a, C>(&'a Round4Provider, &'a mut C);

impl<'a, C> From<(&'a Round4Provider, TreeSessionContext<'a, C, ()>)> for Round4Session<'a, C> {
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a Round4Provider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for Round4Session<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = Round4Tree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for Round4Provider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = Round4Session<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-round4-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}

fn measure_dict_execution(
    prog: &DirectProgram,
    n: usize,
) -> Result<(usize, usize, usize), DirectTestError> {
    let mut src = Vec::new();
    let mut nodes = vec![
        harness::make_node(1, 0, 0, 0, vec![1]),
        harness::make_node(2, 0, 0, 0, Vec::new()),
    ];
    let mut dict_children = Vec::with_capacity(n * 2);
    for _ in 0..n {
        let ks = u32::try_from(src.len()).unwrap_or(0);
        src.extend_from_slice(b"k:");
        dict_children.push(nodes.len());
        nodes.push(harness::make_node(3, 1, ks, ks + 1, Vec::new()));
        let vs = u32::try_from(src.len()).unwrap_or(0);
        src.extend_from_slice(b"v,");
        dict_children.push(nodes.len());
        nodes.push(harness::make_node(4, 2, vs, vs + 1, Vec::new()));
    }
    let end = u32::try_from(src.len()).unwrap_or(0);
    nodes[0].facts.span.end = Offset(end);
    nodes[1].facts.span.end = Offset(end);
    nodes[1].children = dict_children;
    let provider = Round4Provider {
        nodes,
        floats: Vec::new(),
        node_visits: Cell::new(0),
        field_children_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(prog, FileContext::from("dict.py"), ByteSlice::from(&*src))?
        .hits;
    Ok((
        hits.len(),
        provider.node_visits.get(),
        provider.field_children_calls.get(),
    ))
}

#[test]
fn r4_p0_03_multi_valued_non_exporting_dict_fields_avoid_quadratic_reset_to_root()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let dict_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(1)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: vec![StructuralTest::Source(WordText::from("k"))],
                            edges: Vec::new(),
                            capture: CaptureMode::Local,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(2)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(4)],
                            tests: vec![StructuralTest::Source(WordText::from("v"))],
                            edges: Vec::new(),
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
    };
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY | FieldCode(1) | FieldCode(2),
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let prog = compiler.compile_with_capabilities(&[], caps, &[dict_plan])?;
    assert!(
        !prog
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::ResetToRoot { .. })),
        "multi-valued field split must never emit ResetToRoot into another field"
    );

    let (hits_small, visits_small, fc_small) = measure_dict_execution(&prog, 20)?;
    let (hits_large, visits_large, fc_large) = measure_dict_execution(&prog, 80)?;
    assert_eq!(hits_small, 1);
    assert_eq!(hits_large, 1);
    assert!(fc_large <= fc_small + 4);
    assert!(visits_large <= visits_small * 6);
    Ok(())
}

#[test]
fn r4_p0_05_keyed_numeric_order_distinguishes_unequal_floats_normalizes_zero_and_rejects_nan()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let keyed_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Before,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::Fact(SyntaxProperty::NumericOrder),
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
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
    };
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &[keyed_plan])?;
    let fkey = |val: f64| format!("f1{:032x}", u128::from(val.to_bits()));
    let run_pair = |lhs: (String, FloatPrecision),
                    rhs: (String, FloatPrecision)|
     -> Result<usize, DirectTestError> {
        let src = b"a,b";
        let provider = Round4Provider {
            nodes: vec![
                harness::make_node(1, 0, 0, 3, vec![1, 2]),
                harness::make_leaf_node(2, 0, 0, 1, "a"),
                harness::make_leaf_node(2, 0, 2, 3, "b"),
            ],
            floats: vec![None, Some(lhs), Some(rhs)],
            node_visits: Cell::new(0),
            field_children_calls: Cell::new(0),
        };
        Ok(harness::run_screened(&provider, &prog, "f.rs", src)?.len())
    };

    assert_eq!(
        run_pair(
            (fkey(1.0_f64), FloatPrecision::Double),
            (fkey(2.0_f64), FloatPrecision::Double),
        )?,
        0,
        "[1.0, 2.0] must produce ZERO matches under keyed numeric_order"
    );
    assert_eq!(
        run_pair(
            (fkey(1.0_f64), FloatPrecision::Double),
            (fkey(1.0_f64), FloatPrecision::Double),
        )?,
        1
    );
    assert_eq!(
        run_pair(
            (fkey(-0.0_f64), FloatPrecision::Double),
            (fkey(0.0_f64), FloatPrecision::Double),
        )?,
        1
    );
    assert_eq!(
        run_pair(
            (fkey(f64::NAN), FloatPrecision::Double),
            (fkey(f64::NAN), FloatPrecision::Double),
        )?,
        0
    );
    let f32_one = fkey(f64::from(1.0_f32));
    assert_eq!(
        run_pair(
            (fkey(1.0_f64), FloatPrecision::Inferred(f32_one.clone())),
            (f32_one, FloatPrecision::Single),
        )?,
        1
    );
    Ok(())
}
