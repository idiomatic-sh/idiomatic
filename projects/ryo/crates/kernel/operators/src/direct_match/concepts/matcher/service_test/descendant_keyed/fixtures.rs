//! Shared synthetic tree, capability, and dispatch fixtures for keyed descendant unit proofs.

use super::super::super::interface::{MatcherServicePort as _, MatcherSessionServicePort as _};
use super::super::super::service::{MatcherService, MatcherSessionService};
use super::super::super::types::{AncKindCount, NodeStep, RootTokenCache, VmMatchTarget};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::decision_dag;
use crate::direct_match::concepts::decision_dag::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagScratch, DecisionDagServicePort,
    DecisionDagSessionServicePort, ScopedGuardMask,
};
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::evaluator::interface::{
    EvalStreamInput, EvaluatorServicePort, EvaluatorStreamServicePort as _, EvaluatorStreamTarget,
};
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::concepts::matched_hits::schema::{
    HitHeader, MatchedHits, SlabLen, SlabStart,
};
use crate::direct_match::concepts::program_ir::schema::SlotAncCount;
use crate::direct_match::concepts::screener;
use crate::direct_match::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use crate::direct_match::concepts::screener::types::{ActiveScreenView, ScreenerScratch};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes, TRIE_EMPTY};
use crate::direct_match::schema::{BoundSlot, DirectHit, DirectProgram, FileContext};
use crate::direct_walk::schema::AncestorFrame;
use compact_str::CompactString;
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};

#[derive(Clone)]
pub(super) struct ChainNode {
    pub(super) facts: NodeFacts,
    pub(super) children: Vec<usize>,
    pub(super) name: Option<&'static str>,
}

pub(super) struct ChainTree {
    pub(super) nodes: Vec<ChainNode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ChainNodeId(pub(super) usize);

pub(super) struct NoWalk;

impl<'a, V: PreorderVisitorServicePort<ChainNodeId> + 'a> From<(&'a ChainTree, &'a mut V)>
    for NoWalk
{
    fn from((_t, _v): (&'a ChainTree, &'a mut V)) -> Self {
        Self
    }
}

impl PreorderWalkServicePort for NoWalk {
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl SyntaxTreeServicePort for ChainTree {
    type Node = ChainNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = NoWalk
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        ChainNodeId(0)
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.nodes[node.0].children.is_empty() {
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
        self.nodes[node.0].facts
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.nodes[node.0].facts.kind
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        out.0
            .extend(self.nodes[node.0].children.iter().copied().map(ChainNodeId));
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.nodes[node.0].children {
            if self.nodes[child].facts.field == field {
                out.0.push(ChainNodeId(child));
            }
        }
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName
            && let Some(name) = self.nodes[node.0].name
        {
            return Ok(SyntaxValue::Text(CompactString::from(name)));
        }
        Ok(SyntaxValue::Absent)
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
        _out: &mut SyntaxTokenList,
    ) {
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
        if property == SyntaxProperty::StaticName
            && let Some(name) = self.nodes[node.0].name
        {
            return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(name.as_bytes())));
        }
        Ok(SyntaxFactBytes::Absent)
    }
}

pub(super) fn build_depth_chain_plan(
    k_module: u16,
    k_alias: u16,
    k_block: u16,
    k_delete: u16,
    k_name: u16,
) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_module)],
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
                            kinds: vec![KindBits(k_alias)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(0),
                            owner: Count(1),
                            property: MatchProperty::Fact(SyntaxProperty::StaticName),
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(k_name)],
                            tests: vec![StructuralTest::Join {
                                other_slot: Count(1),
                                other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                comparison: Comparison::Equal,
                            }],
                            edges: vec![StructuralEdge {
                                navigation: Navigation::Parent,
                                through: EdgePath::Direct,
                                seal: Seal::Absent,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    line_spatial: LineSpatialFilter::Any,
                                    element: MatchElement::Node,
                                    kinds: vec![KindBits(k_delete)],
                                    tests: Vec::new(),
                                    edges: Vec::new(),
                                    capture: CaptureMode::Local,
                                },
                            }],
                            capture: CaptureMode::Project,
                        },
                    },
                ],
                capture: CaptureMode::Local,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::AncestorCount(Count(0), vec![KindBits(k_block)]),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(Integer::from(500_i64)),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

pub(super) fn default_test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

pub(super) fn mk_facts(kind: u16, start: u32, end: u32) -> NodeFacts {
    NodeFacts {
        kind: KindBits(kind),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset(start),
            end: Offset(end),
        },
        tag: OperatorTag::Absent,
    }
}

pub(super) fn eval_hits<E, T>(
    eval: &E,
    tree: &T,
    program: &DirectProgram,
    file: FileContext<'_>,
    source: SourceBytes<'_>,
    hits: &mut MatchedHits<T::Node>,
) -> Result<Vec<DirectHit>, WalkError>
where
    E: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    let mut collected = Vec::new();
    let outcome = {
        let mut on_hits = |chunk: &[DirectHit]| -> Result<(), WalkError> {
            collected.extend_from_slice(chunk);
            Ok(())
        };
        let stream = E::Stream::from((
            eval,
            tree,
            EvaluatorStreamTarget::Evaluate(EvalStreamInput {
                program,
                file,
                source,
            }),
            &mut on_hits,
        ));
        stream.finish_eval(hits)?
    };
    collected.extend(outcome.hits);
    Ok(collected)
}

pub(super) fn build_depth_chain_tree(
    k_module: u16,
    k_alias: u16,
    k_block: u16,
    k_delete: u16,
    k_name: u16,
    depth: usize,
) -> ChainTree {
    let mut nodes = Vec::with_capacity(depth * 2 + 2);
    nodes.push(ChainNode {
        facts: mk_facts(k_module, 0, 4_000),
        children: vec![1, 2],
        name: None,
    });
    nodes.push(ChainNode {
        facts: mk_facts(k_alias, 0, 1),
        children: Vec::new(),
        name: Some("x"),
    });
    for level in 0..depth {
        let container_idx = nodes.len();
        let leaf_idx = container_idx + 1;
        let next_container = container_idx + 2;
        let kind = if level % 2 == 0 { k_block } else { k_delete };
        let mut ch = vec![leaf_idx];
        if level + 1 < depth {
            ch.push(next_container);
        }
        let pos = u32::try_from(level).unwrap_or(0) * 2 + 2;
        nodes.push(ChainNode {
            facts: mk_facts(kind, pos, 4_000),
            children: ch,
            name: None,
        });
        nodes.push(ChainNode {
            facts: mk_facts(k_name, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    ChainTree { nodes }
}

pub(super) const fn empty_hits<Node>() -> MatchedHits<Node> {
    MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    }
}

pub(super) fn bindings_of<Node>(hits: &MatchedHits<Node>, hdr: HitHeader) -> &[BoundSlot<Node>] {
    let lo = usize::try_from(hdr.bindings_start.0).expect("bindings_start fits");
    let hi = lo + usize::from(hdr.bindings_len.0);
    &hits.bindings[lo..hi]
}

pub(super) fn push_raw<Node: Copy>(
    hits: &mut MatchedHits<Node>,
    clause: ClauseId,
    bindings: &[BoundSlot<Node>],
    anc_counts: &[SlotAncCount],
) {
    let bindings_start = u32::try_from(hits.bindings.len()).expect("bindings_start fits");
    let bindings_len = u16::try_from(bindings.len()).expect("bindings_len fits");
    let anc_start = u32::try_from(hits.anc_counts.len()).expect("anc_start fits");
    let anc_len = u16::try_from(anc_counts.len()).expect("anc_len fits");
    hits.bindings.extend_from_slice(bindings);
    hits.anc_counts.extend_from_slice(anc_counts);
    hits.headers.push(HitHeader {
        clause,
        bindings_start: SlabStart(bindings_start),
        bindings_len: SlabLen(bindings_len),
        anc_start: SlabStart(anc_start),
        anc_len: SlabLen(anc_len),
    });
}

pub(super) fn eval_single_root_starts(
    plan: MatchPlan,
    tree: &ChainTree,
    src_len: usize,
) -> Vec<u32> {
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile plan");
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = MatcherSessionService::from((&matcher, &mut scratch, tree));
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = empty_hits();
    let src = vec![b'x'; src_len];
    let mut step = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(ChainNodeId(0), RootTokenCache::Direct);
    let mut target = VmMatchTarget {
        step: &mut step,
        hits: &mut hits,
    };
    session
        .match_root(
            &mut target,
            ClauseId(0),
            ChainNodeId(0),
            tree.node(ChainNodeId(0)),
            &prog.body.clauses[0],
        )
        .expect("match_root succeeds");
    let eval_svc = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let emitted = eval_hits(
        &eval_svc,
        tree,
        &prog,
        FileContext::from("round5.txt"),
        SourceBytes(&src),
        &mut hits,
    )
    .expect("evaluate succeeds");
    emitted.into_iter().map(|hit| hit.start.0).collect()
}

pub(super) struct Round6Metrics {
    pub(super) starts: Vec<u32>,
    pub(super) total_built_cands: u64,
    pub(super) owner_lookup_steps: u64,
    pub(super) shard_register_steps: u64,
    pub(super) stop_resolve_steps: u64,
    pub(super) probe_work_steps: u64,
    pub(super) slots_len: usize,
    pub(super) retained_cands: usize,
}

fn make_screener_session<'a, S>(
    svc: &'a S,
    scratch: &'a mut ScreenerScratch,
    tree: &'a ChainTree,
) -> S::TableSession<'a, ChainTree>
where
    S: ScreenerServicePort,
{
    S::TableSession::from((svc, scratch, tree))
}

fn make_dag_session<'a, D>(
    svc: &'a D,
    scratch: &'a mut DecisionDagScratch,
    tree: &'a ChainTree,
) -> D::Session<'a, ChainTree>
where
    D: DecisionDagServicePort,
{
    D::Session::from((svc, scratch, tree))
}

struct RootDispatchCtx<'a> {
    prog: &'a DirectProgram,
    tree: &'a ChainTree,
    active: ActiveScreenView<'a>,
    src: &'a [u8],
}

fn dispatch_one_root<D>(
    dag_session: &mut D,
    matcher_session: &mut MatcherSessionService<'_, MatcherService<Off>, ChainTree>,
    ctx: &RootDispatchCtx<'_>,
    root_id: ChainNodeId,
    base_anc: &[AncestorFrame<ChainNodeId>],
    hits: &mut MatchedHits<ChainNodeId>,
) where
    D: DecisionDagSessionServicePort<ChainNodeId>,
{
    let mut base_counts = vec![AncKindCount(0); 32];
    for frame in base_anc {
        let kidx = usize::from(u16::from(frame.kind));
        if kidx < base_counts.len() {
            base_counts[kidx].0 += 1;
        }
    }
    let root_facts = ctx.tree.node(root_id);
    let root_trie = ctx
        .prog
        .body
        .kind_tries
        .get(usize::from(u16::from(root_facts.kind)))
        .copied()
        .unwrap_or(TRIE_EMPTY);
    let mut candidates = Vec::new();
    let mut resumes = Vec::new();
    let start = usize::try_from(root_facts.span.start.0).unwrap_or(0);
    let end = usize::try_from(root_facts.span.end.0).unwrap_or(0);
    let nbytes = ctx.src.get(start..end).unwrap_or(&[]);
    let dag_in = DecisionDagInput {
        program: ctx.prog,
        trie_id: root_trie,
        root: root_id,
        root_facts,
        source: SourceBytes(ctx.src),
        nbytes: SourceBytes(nbytes),
        ancestors: base_anc,
        active_guards: ScopedGuardMask(0),
    };
    let dag_out = DecisionDagOutput {
        candidates: &mut candidates,
        resumes: &mut resumes,
        hits,
    };
    dag_session
        .dispatch(ctx.active, dag_in, dag_out)
        .expect("dag dispatch succeeds");
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut step = NodeStep {
        source: SourceBytes(ctx.src),
        line_starts: &mut line_starts,
        base_ancestors: base_anc,
        base_anc_counts: &base_counts,
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    matcher_session.begin_node(root_id, RootTokenCache::Direct);
    let mut target = VmMatchTarget {
        step: &mut step,
        hits,
    };
    for &cid in &candidates {
        matcher_session
            .match_root(
                &mut target,
                cid,
                root_id,
                root_facts,
                &ctx.prog.body.clauses[cid.0],
            )
            .expect("match_root succeeds");
    }
    for resume in &resumes {
        matcher_session
            .match_root_resume(
                &mut target,
                ctx.prog,
                resume,
                root_id,
                root_facts,
                &ctx.prog.body.clauses[resume.cid.0],
            )
            .expect("match_root_resume succeeds");
    }
}

pub(super) fn eval_roots_with_ancestors(
    plan: MatchPlan,
    tree: &ChainTree,
    roots_and_ancs: &[(usize, Vec<AncestorFrame<usize>>)],
    src_len: usize,
) -> Round6Metrics {
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile plan");
    let eval_for_screen = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener_svc = screener::factory::new(eval_for_screen, Off);
    let mut screen_scratch = screener_svc.new_scratch();
    let dag_svc = decision_dag::factory::new(Off);
    let mut dag_scratch = dag_svc.new_scratch();
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = MatcherSessionService::from((&matcher, &mut scratch, tree));
    let mut hits = empty_hits();
    let src = vec![b'x'; src_len];
    let _admitted = screener_svc.screen_file(
        &mut screen_scratch,
        &prog,
        FileContext::from("r6.txt"),
        SourceBytes(&src),
    );
    {
        let mut table_sess = make_screener_session(&screener_svc, &mut screen_scratch, tree);
        let _tok_plan = table_sess.prepare_tables(&prog, SourceBytes(&src));
    }
    let active = screener_svc.active_view(&screen_scratch);
    let mut dag_session = make_dag_session(&dag_svc, &mut dag_scratch, tree);
    let ctx = RootDispatchCtx {
        prog: &prog,
        tree,
        active,
        src: &src,
    };
    for (root_id, base_anc) in roots_and_ancs {
        let mapped_anc: Vec<AncestorFrame<ChainNodeId>> = base_anc
            .iter()
            .map(|frame| AncestorFrame {
                node: ChainNodeId(frame.node),
                kind: frame.kind,
            })
            .collect();
        dispatch_one_root(
            &mut dag_session,
            &mut session,
            &ctx,
            ChainNodeId(*root_id),
            &mapped_anc,
            &mut hits,
        );
    }
    let state = session.state_for_test();
    let total_built_cands = state.desc_index.total_built_cands.0;
    let owner_lookup_steps = state.desc_index.owner_lookup_steps.0;
    let shard_register_steps = state.desc_index.shard_register_steps.0;
    let stop_resolve_steps = state.desc_index.stop_resolve_steps.0;
    let probe_work_steps = state.desc_index.probe_work_steps.0;
    let slots_len = state.desc_index.slots.len();
    let retained_cands: usize = state
        .desc_index
        .slots
        .iter()
        .map(|slot| slot.cands.len())
        .sum();
    let eval_svc = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let emitted = eval_hits(
        &eval_svc,
        tree,
        &prog,
        FileContext::from("r6.txt"),
        SourceBytes(&src),
        &mut hits,
    )
    .expect("evaluate succeeds");
    let starts = emitted.into_iter().map(|hit| hit.start.0).collect();
    Round6Metrics {
        starts,
        total_built_cands,
        owner_lookup_steps,
        shard_register_steps,
        stop_resolve_steps,
        probe_work_steps,
        slots_len,
        retained_cands,
    }
}
