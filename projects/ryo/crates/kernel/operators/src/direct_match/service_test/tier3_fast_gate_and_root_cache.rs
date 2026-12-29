//! Decision-DAG unit tests: collapsed `effective_kind_trie`, `ParentAscend` correctness,
//! zero-matcher `DirectLeaf` execution (root-only, single-child, and deep multi-level chains),
//! and `ResumeLeaf` prefix handoff.

mod tier3b_fast_gates;

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::concepts::decision_dag;
use super::super::concepts::decision_dag::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagServicePort, DecisionDagSessionServicePort as _,
};
use super::super::concepts::evaluator;
use super::super::concepts::flow_reachability;
use super::super::concepts::screener;
use super::super::concepts::screener::constants::KF_ACTIVE;
use super::super::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use super::super::concepts::screener::types::ScreenerScratch;
use super::super::concepts::vm_ir::schema::TRIE_EMPTY;
use super::super::concepts::vm_ir::trie::TrieNode;
use super::super::interface::DirectMatchServicePort as _;
use super::super::schema::hit_slab::HitSlab;
use super::super::schema::{DirectProgram, ExecutionProfile, FileContext, ScreenMode, SourceBytes};
use super::harness::{DirectTestError, QuietKit, TestPreorderWalk, make_exec, test_caps};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts,
    NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenKindMasks, TokenSelection,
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
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::cell::Cell;

struct CountingNode {
    facts: NodeFacts,
    children: Vec<usize>,
    fact_number: Option<i64>,
    name: Option<&'static str>,
    reads: Cell<usize>,
    materialized: Cell<usize>,
    fail_read: Cell<Flag>,
    has_shadowed: Flag,
}

struct CountingProvider {
    nodes: Vec<CountingNode>,
    absent_nodes: AbsentNodeMask,
    field_child_calls: Cell<usize>,
    field_children_calls: Cell<usize>,
    children_calls: Cell<usize>,
    fact_calls: Cell<usize>,
    capabilities: ProviderCapabilities,
    sem_edge_calls: Cell<usize>,
}

impl CountingProvider {
    fn new(nodes: Vec<CountingNode>) -> Self {
        Self {
            nodes,
            absent_nodes: AbsentNodeMask::Unsupported,
            field_child_calls: Cell::new(0),
            field_children_calls: Cell::new(0),
            children_calls: Cell::new(0),
            fact_calls: Cell::new(0),
            capabilities: test_caps(),
            sem_edge_calls: Cell::new(0),
        }
    }

    fn with_absent_nodes(nodes: Vec<CountingNode>, absent: AbsentNodeMask) -> Self {
        Self {
            absent_nodes: absent,
            ..Self::new(nodes)
        }
    }
}

struct CountingTree<'a>(&'a CountingProvider);

impl SyntaxTreeServicePort for CountingTree<'_> {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.0.nodes[node].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        let entry = &self.0.nodes[node];
        entry.materialized.set(entry.materialized.get() + 1);
        entry.facts
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.0.nodes[node].facts.kind
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        self.0
            .field_child_calls
            .set(self.0.field_child_calls.get() + 1);
        let mut found: Option<usize> = None;
        for &child in &self.0.nodes[node].children {
            if self.0.nodes[child].facts.field == field {
                if found.is_some() {
                    return FieldChild::Multiple;
                }
                found = Some(child);
            }
        }
        match found {
            Some(child) => FieldChild::Single(child),
            None => FieldChild::Absent,
        }
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        self.0
            .field_children_calls
            .set(self.0.field_children_calls.get() + 1);
        for &child in &self.0.nodes[node].children {
            if self.0.nodes[child].facts.field == field {
                out.push(child);
            }
        }
    }
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        self.0.children_calls.set(self.0.children_calls.get() + 1);
        out.extend_from_slice(&self.0.nodes[node].children);
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        self.0.absent_nodes
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn fact(&self, node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.0.fact_calls.set(self.0.fact_calls.get() + 1);
        Ok(match self.0.nodes[node].fact_number {
            Some(num) => SyntaxValue::Number(num.into()),
            None => SyntaxValue::Absent,
        })
    }
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        let entry = &self.0.nodes[node];
        if property == SyntaxProperty::StaticName {
            entry.reads.set(entry.reads.get() + 1);
            if entry.fail_read.get() == Flag::Raised {
                return Err(WalkError::Unsupported);
            }
            if let Some(name) = entry.name {
                return Ok(FactBytesMatch::Found(inspect(name.as_bytes())));
            }
        }
        Ok(FactBytesMatch::Absent)
    }
    fn token_fact(
        &self,
        _owner: Self::Node,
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
    fn span_tokens(
        &self,
        _node: Self::Node,
        _span: ByteSpan,
        _selection: TokenSelection,
        _out: &mut Vec<SyntaxToken>,
    ) {
    }
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        if edge == SemanticEdge::Shadowed && self.0.nodes[node].has_shadowed == Flag::Raised {
            NodeLookup::Found(node)
        } else {
            NodeLookup::Absent
        }
    }
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        self.semantic_edge(node, edge)
    }
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        self.0.sem_edge_calls.set(self.0.sem_edge_calls.get() + 1);
        if edge == SemanticEdge::Shadowed {
            self.0.nodes[node].has_shadowed
        } else {
            Flag::Lowered
        }
    }
    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<Self::Node>) {}
    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
}

struct CountingSession<'a, C>(&'a CountingProvider, &'a mut C);

impl<'a, C> From<(&'a CountingProvider, &'a mut C, &'a mut ())> for CountingSession<'a, C> {
    fn from((provider, consumer, ()): (&'a CountingProvider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for CountingSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = CountingTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for CountingProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CountingSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> String {
        String::from("dag-counting-provider")
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        self.capabilities
    }
}

fn prepare_tables_for<S>(
    sc: &S,
    scratch: &mut ScreenerScratch,
    tree: &CountingTree<'_>,
    program: &DirectProgram,
    source: SourceBytes<'_>,
) where
    S: ScreenerServicePort,
{
    let mut tbl = S::TableSession::from((sc, scratch, tree));
    let _plan = tbl.prepare_tables(program, source);
}

fn node(
    kind: u16,
    field: u16,
    start: u32,
    end: u32,
    tag: OperatorTag,
    children: Vec<usize>,
) -> CountingNode {
    CountingNode {
        facts: NodeFacts {
            kind: KindBits(kind),
            field: FieldCode(field),
            span: ByteSpan {
                start: Offset(start),
                end: Offset(end),
            },
            tag,
        },
        children,
        fact_number: None,
        name: None,
        reads: Cell::new(0),
        materialized: Cell::new(0),
        fail_read: Cell::new(Flag::Lowered),
        has_shadowed: Flag::Lowered,
    }
}

fn plan(root: StructuralMatch) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

fn shape(
    kinds: Vec<KindBits>,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds,
        tests,
        edges,
        capture,
    }
}

fn edge(navigation: Navigation, seal: Seal, target: StructuralMatch) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
    }
}

fn dispatch_single_root<S, D>(
    sc: &S,
    sc_scratch: &ScreenerScratch,
    dispatcher: &D,
    tree: &CountingTree<'_>,
    program: &DirectProgram,
    root_idx: usize,
    src: &[u8],
) -> Result<(usize, usize, usize, u64, u64), WalkError>
where
    S: ScreenerServicePort,
    D: DecisionDagServicePort,
{
    let view = sc.active_view(sc_scratch);
    let root_facts = tree.node(root_idx);
    let kidx = usize::from(u16::from(root_facts.kind));
    let trie_id = view
        .effective_kind_trie
        .get(kidx)
        .copied()
        .unwrap_or(TRIE_EMPTY);
    let mut td_scratch = dispatcher.new_scratch();
    dispatcher.reset_file(&mut td_scratch, Count(program.body.clauses.len()));
    let mut cands = Vec::new();
    let mut resumes = Vec::new();
    let mut hits = HitSlab::new();
    let lo = usize::try_from(root_facts.span.start.0).unwrap_or(0);
    let hi = usize::try_from(root_facts.span.end.0).unwrap_or(src.len());
    {
        let mut session = D::Session::from((dispatcher, &mut td_scratch, tree));
        session.dispatch(
            view,
            DecisionDagInput {
                program,
                source: SourceBytes(src),
                ancestors: &[],
                root: root_idx,
                root_facts,
                nbytes: SourceBytes(&src[lo..hi]),
                trie_id,
                active_guards: 0,
            },
            DecisionDagOutput {
                candidates: &mut cands,
                resumes: &mut resumes,
                hits: &mut hits,
            },
        )?;
    }
    Ok((
        cands.len(),
        resumes.len(),
        hits.len(),
        td_scratch.direct_leaf_emits_for_test(),
        td_scratch.resume_leaf_emits_for_test(),
    ))
}

#[test]
fn effective_kind_trie_collapses_dead_splits_and_clears_kf_active() -> Result<(), DirectTestError> {
    let mut dead_text_plan = plan(shape(
        vec![KindBits(10)],
        vec![StructuralTest::Source(WordText::from("dead_needle_xyz"))],
        Vec::new(),
        CaptureMode::Project,
    ));
    dead_text_plan.first.conditions.push(MatchCondition {
        left: MatchValue::Read(Count(0), MatchProperty::File),
        comparison: Comparison::Matches,
        right: MatchValue::Bytes(WordText::from("^only_other\\.rs$")),
    });
    let plans = vec![
        dead_text_plan,
        plan(shape(
            vec![KindBits(10)],
            Vec::new(),
            vec![edge(
                Navigation::Parent,
                Seal::Exists,
                shape(
                    vec![KindBits(1)],
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        )),
        plan(shape(
            vec![KindBits(14)],
            vec![StructuralTest::Source(WordText::from("never_in_file_qrs"))],
            Vec::new(),
            CaptureMode::Project,
        )),
    ];
    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], test_caps(), &plans)?;
    let src = b"z_ok a_no";
    let provider = CountingProvider::new(vec![
        node(1, 0, 0, 9, OperatorTag::Absent, vec![1, 2]),
        node(10, 0, 0, 4, OperatorTag::Absent, vec![]),
        node(14, 0, 5, 9, OperatorTag::Absent, vec![]),
    ]);

    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let sc = screener::factory::new(eval, QuietKit);
    let mut sc_scratch = sc.new_scratch();
    assert_eq!(
        sc.screen_file(&mut sc_scratch, &program, "t.rs".into(), SourceBytes(src)),
        Flag::Raised
    );
    let tree = CountingTree(&provider);
    prepare_tables_for(&sc, &mut sc_scratch, &tree, &program, SourceBytes(src));
    let view = sc.active_view(&sc_scratch);
    assert!(view.effective_kind_trie.len() > 14);
    assert!(view.kind_flags.len() > 14);
    assert_ne!(view.effective_kind_trie[10], TRIE_EMPTY);
    assert_ne!(view.kind_flags[10].0 & KF_ACTIVE, 0);
    assert_eq!(view.effective_kind_trie[14], TRIE_EMPTY);
    assert_eq!(view.kind_flags[14].0 & KF_ACTIVE, 0);

    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let mut profile = ExecutionProfile::from(&program);
    let outcome = exec.execute_profiled(
        &mut scratch,
        &program,
        FileContext::from("t.rs"),
        ByteSlice::from(src.as_slice()),
        &mut profile,
    )?;
    let hit_rules: Vec<usize> = outcome.hits.iter().map(|hit| hit.rule.0).collect();
    assert_eq!(hit_rules, vec![1]);
    assert!(profile.structural_hits.0 >= 1);
    Ok(())
}

#[test]
fn parent_ascend_rejects_mismatched_grandparent_and_matches_exact_grandparent()
-> Result<(), DirectTestError> {
    let plans = vec![plan(shape(
        vec![KindBits(10)],
        vec![StructuralTest::Fact {
            property: SyntaxProperty::BindingReads,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Number(0.into()),
        }],
        vec![
            edge(
                Navigation::Parent,
                Seal::Exists,
                shape(
                    vec![KindBits(2)],
                    Vec::new(),
                    vec![edge(
                        Navigation::Parent,
                        Seal::Exists,
                        shape(
                            vec![KindBits(3)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    )],
                    CaptureMode::Local,
                ),
            ),
            edge(
                Navigation::Shadowed,
                Seal::Exists,
                shape(
                    vec![KindBits(10)],
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Local,
                ),
            ),
        ],
        CaptureMode::Project,
    ))];

    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], test_caps(), &plans)?;

    let wrong_grandparent = CountingProvider::new(vec![
        node(4, 0, 0, 4, OperatorTag::Absent, vec![1]),
        node(2, 0, 0, 4, OperatorTag::Absent, vec![2]),
        CountingNode {
            fact_number: Some(0),
            has_shadowed: Flag::Raised,
            ..node(10, 0, 0, 4, OperatorTag::Absent, vec![])
        },
    ]);
    let exec1 = make_exec(&wrong_grandparent);
    let mut scratch1 = exec1.new_scratch();
    let out1 = exec1.execute(
        &mut scratch1,
        &program,
        FileContext::from("a.rs"),
        ByteSlice::from(b"abcd".as_slice()),
        ScreenMode::Screened,
    )?;
    assert_eq!(out1.hits.len(), 0);

    let right_grandparent = CountingProvider::new(vec![
        node(3, 0, 0, 4, OperatorTag::Absent, vec![1]),
        node(2, 0, 0, 4, OperatorTag::Absent, vec![2]),
        CountingNode {
            fact_number: Some(0),
            has_shadowed: Flag::Raised,
            ..node(10, 0, 0, 4, OperatorTag::Absent, vec![])
        },
    ]);
    let exec2 = make_exec(&right_grandparent);
    let mut scratch2 = exec2.new_scratch();
    let out2 = exec2.execute(
        &mut scratch2,
        &program,
        FileContext::from("b.rs"),
        ByteSlice::from(b"abcd".as_slice()),
        ScreenMode::Screened,
    )?;
    assert_eq!(out2.hits.len(), 1);
    Ok(())
}

#[test]
fn root_only_and_single_child_captured_clauses_compile_to_direct_leaf_with_zero_matcher_calls()
-> Result<(), DirectTestError> {
    let plans = vec![
        plan(shape(
            vec![KindBits(15)],
            vec![StructuralTest::Source(WordText::from("exact_hit"))],
            Vec::new(),
            CaptureMode::Project,
        )),
        plan(shape(
            vec![KindBits(16)],
            Vec::new(),
            vec![edge(
                Navigation::Field(FieldCode(1)),
                Seal::Exists,
                shape(
                    vec![KindBits(20)],
                    vec![StructuralTest::Source(WordText::from("eval"))],
                    Vec::new(),
                    CaptureMode::Project,
                ),
            )],
            CaptureMode::Local,
        )),
    ];
    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], test_caps(), &plans)?;
    assert!(
        program
            .body
            .trie_arena
            .iter()
            .filter(|n| matches!(n, TrieNode::DirectLeaf(_)))
            .count()
            >= 2,
        "both root-only and single-child captured clauses must promote to TrieNode::DirectLeaf"
    );

    let src = b"exact_hit eval(x)";
    let provider = CountingProvider::new(vec![
        node(1, 0, 0, 17, OperatorTag::Absent, vec![1, 2]),
        node(15, 0, 0, 9, OperatorTag::Absent, vec![]),
        node(16, 0, 10, 17, OperatorTag::Absent, vec![3]),
        node(20, 1, 10, 14, OperatorTag::Absent, vec![]),
    ]);
    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let sc = screener::factory::new(eval, QuietKit);
    let mut sc_scratch = sc.new_scratch();
    assert_eq!(
        sc.screen_file(&mut sc_scratch, &program, "dl.rs".into(), SourceBytes(src)),
        Flag::Raised
    );
    let tree = CountingTree(&provider);
    prepare_tables_for(&sc, &mut sc_scratch, &tree, &program, SourceBytes(src));
    let dispatcher = decision_dag::factory::new(QuietKit);

    let (c1, r1, h1, dl1, _) =
        dispatch_single_root(&sc, &sc_scratch, &dispatcher, &tree, &program, 1, src)?;
    assert_eq!((c1, r1, h1, dl1), (0, 0, 1, 1));

    let (c2, r2, h2, dl2, _) =
        dispatch_single_root(&sc, &sc_scratch, &dispatcher, &tree, &program, 2, src)?;
    assert_eq!((c2, r2, h2, dl2), (0, 0, 1, 1));

    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let outcome = exec.execute(
        &mut scratch,
        &program,
        FileContext::from("dl.rs"),
        ByteSlice::from(src.as_slice()),
        ScreenMode::Screened,
    )?;
    let got: Vec<(usize, u32, u32)> = outcome
        .hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 0, 9), (1, 10, 14)]);
    Ok(())
}
