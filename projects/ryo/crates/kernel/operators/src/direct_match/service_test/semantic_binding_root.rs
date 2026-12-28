//! Task 4d proofs: Tier 2B `FileSemanticSummary` + `BindingRoot` walk axis parity & dormancy.

mod laziness;

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::harness::{QuietKit, run_screened, span, test_caps};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingState, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts,
    NodeInterest, NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge,
    SemanticSummaryMask, SiblingEdges, SyntaxToken, TokenKindMasks, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, ProviderCapabilities, SyntaxTreeProviderServicePort,
    SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    OrBranches, Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::{Cell, RefCell};

#[derive(Clone)]
struct SemNode {
    facts: NodeFacts,
    children: Vec<usize>,
    reads: Option<i64>,
    value_reads: Option<i64>,
    writes: Option<i64>,
    binding_state: Option<&'static str>,
    shadowed_target: Option<usize>,
    flow_reachable: Option<i64>,
    flow_implicit_return: Option<i64>,
}

impl SemNode {
    fn base(kind: u16, start: u32, end: u32) -> Self {
        Self {
            facts: NodeFacts {
                kind: KindBits(kind),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: span(start, end),
            },
            children: Vec::new(),
            reads: None,
            value_reads: None,
            writes: None,
            binding_state: None,
            shadowed_target: None,
            flow_reachable: None,
            flow_implicit_return: None,
        }
    }
}

struct SemWalk<'a, 't, V> {
    tree: &'a SemTree<'t>,
    visitor: &'a mut V,
}

impl<'a, 't, V: PreorderVisitorServicePort<usize> + 'a> From<(&'a SemTree<'t>, &'a mut V)>
    for SemWalk<'a, 't, V>
{
    fn from((tree, visitor): (&'a SemTree<'t>, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<V: PreorderVisitorServicePort<usize>> SemWalk<'_, '_, V> {
    fn walk_node(&mut self, id: usize) -> Result<(), WalkError> {
        let node = &self.tree.nodes[id];
        match self.visitor.interest(node.facts.kind) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => {
                for &child in &node.children {
                    self.walk_node(child)?;
                }
            }
            NodeInterest::AncestorsOnly => {
                if !node.children.is_empty()
                    && self.visitor.enter_ancestor(id, node.facts.kind)?
                        != WalkDecision::SkipSubtree
                {
                    for &child in &node.children {
                        self.walk_node(child)?;
                    }
                    self.visitor.leave(id);
                }
            }
            NodeInterest::Visit => {
                if node.children.is_empty() {
                    self.visitor.visit_leaf(id, node.facts)?;
                } else if self.visitor.enter(id, node.facts)? != WalkDecision::SkipSubtree {
                    for &child in &node.children {
                        self.walk_node(child)?;
                    }
                    self.visitor.leave(id);
                } else {
                    // Visitor pruned subtree intentionally.
                }
            }
        }
        Ok(())
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for SemWalk<'_, '_, V> {
    fn run(mut self) -> Result<(), WalkError> {
        self.tree
            .preorder_runs
            .set(self.tree.preorder_runs.get() + 1);
        self.walk_node(0)
    }
}

struct SemTree<'a> {
    nodes: &'a [SemNode],
    summary: FileSemanticSummary,
    preorder_runs: &'a Cell<usize>,
    summary_calls: &'a Cell<usize>,
    binding_calls: &'a RefCell<Vec<BindingNodeFilter>>,
}

impl<'t> SyntaxTreeServicePort for SemTree<'t> {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = SemWalk<'a, 't, V>
    where
        Self: 'a;

    fn root(&self) -> usize {
        0
    }
    fn node(&self, node: usize) -> NodeFacts {
        self.nodes[node].facts
    }
    fn node_kind(&self, node: usize) -> KindBits {
        self.nodes[node].facts.kind
    }
    fn is_leaf(&self, node: usize) -> Flag {
        if self.nodes[node].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn sibling_edges(&self, _node: usize) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn operator(&self, _node: usize) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: usize, out: &mut Vec<usize>) {
        out.extend_from_slice(&self.nodes[node].children);
    }
    fn field_children(&self, _node: usize, _field: FieldCode, _out: &mut Vec<usize>) {}
    fn field_child(&self, _node: usize, _field: FieldCode) -> FieldChild<usize> {
        FieldChild::Absent
    }
    fn tokens(&self, _node: usize, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn span_tokens(
        &self,
        _node: usize,
        _span: ByteSpan,
        _selection: TokenSelection,
        _out: &mut Vec<SyntaxToken>,
    ) {
    }
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn fact(&self, node: usize, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let item = &self.nodes[node];
        let val = match property {
            SyntaxProperty::BindingReads => item
                .reads
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::BindingValueReads => item
                .value_reads
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::BindingWrites => item
                .writes
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::BindingState => match item.binding_state {
                Some("unbound") => SyntaxValue::BindingState(BindingState::Unbound),
                Some("alternative-declarations") => {
                    SyntaxValue::BindingState(BindingState::AlternativeDeclarations)
                }
                Some(text) => SyntaxValue::Text(text.into()),
                None => SyntaxValue::Absent,
            },
            SyntaxProperty::FlowReachable => item
                .flow_reachable
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::FlowImplicitReturn => item
                .flow_implicit_return
                .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
            SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::RangeStart
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::ScopeId
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ConstantKey => SyntaxValue::Absent,
        };
        Ok(val)
    }
    fn with_fact_bytes<R>(
        &self,
        node: usize,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if property == SyntaxProperty::BindingState
            && let Some(text) = self.nodes[node].binding_state
        {
            return Ok(FactBytesMatch::Found(inspect(text.as_bytes())));
        }
        Ok(FactBytesMatch::Absent)
    }
    fn token_fact(
        &self,
        _owner: usize,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        self.summary_calls.set(self.summary_calls.get() + 1);
        self.summary
    }
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<usize>) {
        self.binding_calls.borrow_mut().push(filter);
        for (idx, item) in self.nodes.iter().enumerate() {
            let matches = match filter {
                BindingNodeFilter::ZeroRead => item.reads == Some(0),
                BindingNodeFilter::ZeroValueRead => item.value_reads == Some(0),
                BindingNodeFilter::SingleRead => item.reads == Some(1),
                BindingNodeFilter::Unbound => item.binding_state == Some("unbound"),
                BindingNodeFilter::AlternativeDeclarations => {
                    item.binding_state == Some("alternative-declarations")
                }
                BindingNodeFilter::Shadowed => item.shadowed_target.is_some(),
                BindingNodeFilter::WriteWithoutRead => {
                    item.writes.is_some_and(|cnt| cnt > 0) && item.reads == Some(0)
                }
                BindingNodeFilter::AllBindings => {
                    item.reads.is_some()
                        || item.value_reads.is_some()
                        || item.binding_state.is_some()
                        || item.shadowed_target.is_some()
                }
            };
            if matches {
                out.push(idx);
            }
        }
    }
    fn flow_region(&self, _entry: usize) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_edge(&self, node: usize, edge: SemanticEdge) -> NodeLookup<usize> {
        match edge {
            SemanticEdge::Shadowed => self.nodes[node]
                .shadowed_target
                .map_or(NodeLookup::Absent, NodeLookup::Found),
            SemanticEdge::Declaration => NodeLookup::Absent,
        }
    }
    fn semantic_edge_with_ancestors(
        &self,
        node: usize,
        edge: SemanticEdge,
        ancestors: &mut Vec<usize>,
    ) -> NodeLookup<usize> {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(target) => {
                ancestors.push(0);
                NodeLookup::Found(target)
            }
            NodeLookup::Absent => NodeLookup::Absent,
        }
    }
    fn has_semantic_edge(&self, node: usize, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
}

struct SemProvider {
    nodes: Vec<SemNode>,
    summary: FileSemanticSummary,
    caps: ProviderCapabilities,
    preorder_runs: Cell<usize>,
    summary_calls: Cell<usize>,
    binding_calls: RefCell<Vec<BindingNodeFilter>>,
}

impl SemProvider {
    fn new(nodes: Vec<SemNode>, summary: FileSemanticSummary, caps: ProviderCapabilities) -> Self {
        Self {
            nodes,
            summary,
            caps,
            preorder_runs: Cell::new(0),
            summary_calls: Cell::new(0),
            binding_calls: RefCell::new(Vec::new()),
        }
    }
}

struct SemSession<'a, C>(&'a SemProvider, &'a mut C);

impl<'a, C> From<(&'a SemProvider, &'a mut C, &'a mut ())> for SemSession<'a, C> {
    fn from((provider, consumer, ()): (&'a SemProvider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for SemSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = SemTree {
            nodes: &self.0.nodes,
            summary: self.0.summary,
            preorder_runs: &self.0.preorder_runs,
            summary_calls: &self.0.summary_calls,
            binding_calls: &self.0.binding_calls,
        };
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for SemProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SemSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn provider_identity(&self) -> String {
        String::from("semantic-binding-root-fixture")
    }

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.caps
    }
}

fn node_plan(
    kind: u16,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    or_groups: Vec<OrBranches>,
) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(kind)],
                tests,
                edges,
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups,
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

fn fact_num_plan(
    kind: u16,
    property: SyntaxProperty,
    comparison: Comparison,
    num: i64,
) -> MatchPlan {
    node_plan(
        kind,
        vec![StructuralTest::Fact {
            property,
            comparison,
            value: StructuralFactValue::Number(num.into()),
        }],
        Vec::new(),
        Vec::new(),
    )
}

fn binding_state_plan(state: &str) -> MatchPlan {
    node_plan(
        1,
        vec![StructuralTest::Fact {
            property: SyntaxProperty::BindingState,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Bytes(WordText::from(state.to_owned())),
        }],
        Vec::new(),
        Vec::new(),
    )
}

fn shadowed_edge(seal: Seal) -> StructuralEdge {
    StructuralEdge {
        navigation: Navigation::Shadowed,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(1)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Local,
        },
    }
}

fn shadowed_plan() -> MatchPlan {
    node_plan(1, Vec::new(), vec![shadowed_edge(Seal::Exists)], Vec::new())
}

fn write_without_read_plan() -> MatchPlan {
    node_plan(
        1,
        vec![
            StructuralTest::Fact {
                property: SyntaxProperty::BindingWrites,
                comparison: Comparison::Greater,
                value: StructuralFactValue::Number(0.into()),
            },
            StructuralTest::Fact {
                property: SyntaxProperty::BindingReads,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Number(0.into()),
            },
        ],
        Vec::new(),
        Vec::new(),
    )
}

fn build_all_semantic_plans() -> Vec<MatchPlan> {
    // Rules 0..7 cover all 7 BindingNodeFilter variants; rules 7..9 cover FlowReachable & FlowImplicitReturn.
    let mut plans = vec![
        fact_num_plan(1, SyntaxProperty::BindingReads, Comparison::Equal, 0),
        fact_num_plan(1, SyntaxProperty::BindingValueReads, Comparison::Equal, 0),
        fact_num_plan(1, SyntaxProperty::BindingReads, Comparison::Equal, 1),
        binding_state_plan("unbound"),
        binding_state_plan("alternative-declarations"),
        shadowed_plan(),
        write_without_read_plan(),
        fact_num_plan(2, SyntaxProperty::FlowReachable, Comparison::Equal, 0),
        fact_num_plan(3, SyntaxProperty::FlowImplicitReturn, Comparison::Equal, 1),
    ];
    // Rule 9: disjunctive `or(...)` must NOT set `required_semantic` (soundness check).
    plans.push(node_plan(
        1,
        Vec::new(),
        Vec::new(),
        vec![OrBranches(vec![
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::BindingReads)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(0.into()),
            }],
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::BindingReads)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(2.into()),
            }],
        ])],
    ));
    // Rule 10: negated `Seal::Absent` on Shadowed must NOT require HAS_SHADOWED_BINDING.
    plans.push(node_plan(
        1,
        Vec::new(),
        vec![shadowed_edge(Seal::Absent)],
        Vec::new(),
    ));
    plans
}

fn build_rich_semantic_tree() -> (Vec<SemNode>, SemanticSummaryMask) {
    let mut root = SemNode::base(0, 0, 80);
    root.children = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

    let mut n1_zero_read = SemNode::base(1, 0, 5);
    n1_zero_read.reads = Some(0);
    n1_zero_read.value_reads = Some(1);

    let mut n2_zero_val_read = SemNode::base(1, 6, 11);
    n2_zero_val_read.reads = Some(2);
    n2_zero_val_read.value_reads = Some(0);

    let mut n3_single_read = SemNode::base(1, 12, 17);
    n3_single_read.reads = Some(1);

    let mut n4_unbound = SemNode::base(1, 18, 23);
    n4_unbound.binding_state = Some("unbound");

    let mut n5_alt_decl = SemNode::base(1, 24, 29);
    n5_alt_decl.binding_state = Some("alternative-declarations");

    let mut n6_shadowed = SemNode::base(1, 30, 35);
    n6_shadowed.shadowed_target = Some(3);

    let mut n7_write_no_read = SemNode::base(1, 36, 41);
    n7_write_no_read.writes = Some(2);
    n7_write_no_read.reads = Some(0);

    let mut n8_unreachable = SemNode::base(2, 42, 47);
    n8_unreachable.flow_reachable = Some(0);

    let mut n9_implicit_ret = SemNode::base(3, 48, 53);
    n9_implicit_ret.flow_implicit_return = Some(1);

    let mut n10_two_reads = SemNode::base(1, 54, 59);
    n10_two_reads.reads = Some(2);

    let full_mask = SemanticSummaryMask::EMPTY
        .with(SemanticSummaryMask::HAS_ZERO_READ_BINDING)
        .with(SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING)
        .with(SemanticSummaryMask::HAS_SINGLE_READ_BINDING)
        .with(SemanticSummaryMask::HAS_UNBOUND_NAME)
        .with(SemanticSummaryMask::HAS_ALT_DECL_BINDING)
        .with(SemanticSummaryMask::HAS_SHADOWED_BINDING)
        .with(SemanticSummaryMask::HAS_WRITE_WITHOUT_READ)
        .with(SemanticSummaryMask::HAS_UNREACHABLE_FLOW)
        .with(SemanticSummaryMask::HAS_IMPLICIT_RETURN);

    let nodes = vec![
        root,
        n1_zero_read,
        n2_zero_val_read,
        n3_single_read,
        n4_unbound,
        n5_alt_decl,
        n6_shadowed,
        n7_write_no_read,
        n8_unreachable,
        n9_implicit_ret,
        n10_two_reads,
    ];
    (nodes, full_mask)
}

#[test]
fn tier2b_semantic_summary_and_binding_root_parity_across_all_filters_and_flags() {
    let compiler = compiler::factory::new(QuietKit);
    let plans = build_all_semantic_plans();
    let (nodes, full_mask) = build_rich_semantic_tree();
    let source = vec![b'x'; 80];

    let supported_caps = ProviderCapabilities {
        binding_root_axis: BindingRootSupport::Supported,
        ..test_caps()
    };
    let unsupported_caps = ProviderCapabilities {
        binding_root_axis: BindingRootSupport::Unsupported,
        ..test_caps()
    };

    let prog_supported = compiler
        .compile_with_capabilities(&[], supported_caps, &plans)
        .expect("compile supported Tier 2B pack");
    let prog_unsupported = compiler
        .compile_with_capabilities(&[], unsupported_caps, &plans)
        .expect("compile unsupported baseline pack");

    // Verify all 7 binding-root plans classified onto binding_root_clauses, and `or`/`not` did not set required_semantic.
    assert_eq!(prog_supported.body.binding_root_clauses.len(), 7);
    assert_eq!(prog_unsupported.body.binding_root_clauses.len(), 0);
    assert_eq!(prog_supported.body.clauses.len(), 11);
    let or_clause = prog_supported
        .body
        .clauses
        .iter()
        .find(|clause| clause.rule.0 == 9)
        .expect("rule 9 or-clause compiled");
    let neg_clause = prog_supported
        .body
        .clauses
        .iter()
        .find(|clause| clause.rule.0 == 10)
        .expect("rule 10 negated-clause compiled");
    assert_eq!(
        or_clause.required_semantic.is_empty(),
        Flag::Raised,
        "disjunctive or(...) clause must keep empty required_semantic"
    );
    assert_eq!(
        neg_clause.required_semantic.is_empty(),
        Flag::Raised,
        "negated Seal::Absent clause must keep empty required_semantic"
    );

    let indexed_provider = SemProvider::new(
        nodes.clone(),
        FileSemanticSummary::Supported(full_mask),
        supported_caps,
    );
    let baseline_provider =
        SemProvider::new(nodes, FileSemanticSummary::Unsupported, unsupported_caps);

    let mut hits_supported: Vec<(usize, u32, u32)> =
        run_screened(&indexed_provider, &prog_supported, "sem.rs", &source)
            .expect("supported run")
            .into_iter()
            .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
            .collect();
    let mut hits_unsupported: Vec<(usize, u32, u32)> =
        run_screened(&baseline_provider, &prog_unsupported, "sem.rs", &source)
            .expect("unsupported run")
            .into_iter()
            .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
            .collect();
    hits_supported.sort_unstable();
    hits_unsupported.sort_unstable();

    assert_eq!(
        hits_supported, hits_unsupported,
        "100% differential parity between Tier 2B (BindingRoot + SemanticSummary) and baseline preorder walk"
    );
    // Sanity check every rule 0..=10 produced at least one hit so none were trivially vacuous.
    for rule_idx in 0_usize..=10_usize {
        assert!(
            hits_supported.iter().any(|&(rule, _, _)| rule == rule_idx),
            "rule {rule_idx} must produce at least one hit in the parity fixture"
        );
    }
}

#[test]
fn tier2b_empty_summary_and_binding_root_only_pack_skip_preorder_walk() {
    let compiler = compiler::factory::new(QuietKit);
    let supported_caps = ProviderCapabilities {
        binding_root_axis: BindingRootSupport::Supported,
        ..test_caps()
    };
    // Pack containing ONLY the 7 binding-root clauses (zero non-binding-root preorder clauses).
    let binding_only_plans = vec![
        fact_num_plan(1, SyntaxProperty::BindingReads, Comparison::Equal, 0),
        fact_num_plan(1, SyntaxProperty::BindingValueReads, Comparison::Equal, 0),
        fact_num_plan(1, SyntaxProperty::BindingReads, Comparison::Equal, 1),
        binding_state_plan("unbound"),
        binding_state_plan("alternative-declarations"),
        shadowed_plan(),
        write_without_read_plan(),
    ];
    let prog = compiler
        .compile_with_capabilities(&[], supported_caps, &binding_only_plans)
        .expect("compile binding-root-only pack");
    let (nodes, _) = build_rich_semantic_tree();
    let source = vec![b'x'; 80];

    // 1. Empty semantic summary prunes ALL 7 clauses => ZERO preorder walk AND ZERO binding_nodes calls!
    let prov_empty = SemProvider::new(
        nodes.clone(),
        FileSemanticSummary::Supported(SemanticSummaryMask::EMPTY),
        supported_caps,
    );
    let empty_hits = run_screened(&prov_empty, &prog, "clean.rs", &source).expect("run");
    assert_eq!(empty_hits, Vec::new());
    assert_eq!(
        prov_empty.preorder_runs.get(),
        0,
        "empty SemanticSummaryMask must skip preorder AST walk completely"
    );
    assert_eq!(
        prov_empty.binding_calls.borrow().len(),
        0,
        "empty SemanticSummaryMask must make zero binding_nodes calls"
    );

    // 2. Partial summary with ONLY HAS_UNBOUND_NAME + HAS_SHADOWED_BINDING => ZERO preorder walk,
    //    and binding_nodes is called ONCE for Unbound and ONCE for Shadowed ONLY!
    let partial_mask = SemanticSummaryMask::EMPTY
        .with(SemanticSummaryMask::HAS_UNBOUND_NAME)
        .with(SemanticSummaryMask::HAS_SHADOWED_BINDING);
    let prov_partial = SemProvider::new(
        nodes,
        FileSemanticSummary::Supported(partial_mask),
        supported_caps,
    );
    let partial_hits = run_screened(&prov_partial, &prog, "partial.rs", &source).expect("run");
    let got_rules: Vec<usize> = partial_hits.iter().map(|hit| hit.rule.0).collect();
    assert_eq!(got_rules, vec![3, 5]);
    assert_eq!(
        prov_partial.preorder_runs.get(),
        0,
        "binding-root-only pack must bypass preorder AST walk completely"
    );
    let calls = prov_partial.binding_calls.borrow().clone();
    assert_eq!(
        calls,
        vec![BindingNodeFilter::Shadowed, BindingNodeFilter::Unbound],
        "binding_nodes must be called AT MOST ONCE per active needed filter only"
    );
}
