//! Unit proofs for O(N) parent-linked `anc_pool` and O(D) `anc_counts` storage in `DescKeyIndex` (R2.05 / R3.06).

mod r4_08_anc_counts;
mod round5_anc_lifetime;
mod round5_codex;
mod round6_codex;
mod round6_codex_perf;
mod round6_diff;
mod scaling;

use super::super::super::interface::{MatcherServicePort as _, MatcherSessionServicePort as _};
use super::super::super::types::{MatchTarget, NodeStep, RootTokenCache};
use super::super::MatcherService;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::evaluator::interface::{
    EvaluatorServicePort, EvaluatorSessionServicePort as _,
};
use crate::direct_match::schema::{ClauseId, FileContext, QuietMatcherObserver, SourceBytes};
use compact_str::CompactString;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts, NodeLookup,
    NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxToken,
    TokenSelection,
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
struct ChainNode {
    facts: NodeFacts,
    children: Vec<usize>,
    name: Option<&'static str>,
}

struct ChainTree {
    nodes: Vec<ChainNode>,
}

struct NoWalk;
impl<'a, V: PreorderVisitorServicePort<usize> + 'a> From<(&'a ChainTree, &'a mut V)> for NoWalk {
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
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = NoWalk
    where
        Self: 'a;

    fn root(&self) -> usize {
        0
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
    fn field_child(&self, _node: usize, _field: FieldCode) -> FieldChild<usize> {
        FieldChild::Multiple
    }
    fn node(&self, node: usize) -> NodeFacts {
        self.nodes[node].facts
    }
    fn node_kind(&self, node: usize) -> KindBits {
        self.nodes[node].facts.kind
    }
    fn operator(&self, _node: usize) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: usize, out: &mut Vec<usize>) {
        out.extend_from_slice(&self.nodes[node].children);
    }
    fn field_children(&self, node: usize, field: FieldCode, out: &mut Vec<usize>) {
        for &child in &self.nodes[node].children {
            if self.nodes[child].facts.field == field {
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
            && let Some(name) = self.nodes[node].name
        {
            return Ok(SyntaxValue::Text(CompactString::from(name)));
        }
        Ok(SyntaxValue::Absent)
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
    fn span_tokens(
        &self,
        _node: usize,
        _span: ByteSpan,
        _selection: TokenSelection,
        _out: &mut Vec<SyntaxToken>,
    ) {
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
    fn semantic_edge(&self, _node: usize, _edge: SemanticEdge) -> NodeLookup<usize> {
        NodeLookup::Absent
    }
    fn semantic_edge_with_ancestors(
        &self,
        _node: usize,
        _edge: SemanticEdge,
        _ancestors: &mut Vec<usize>,
    ) -> NodeLookup<usize> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _node: usize, _edge: SemanticEdge) -> Flag {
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
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if property == SyntaxProperty::StaticName
            && let Some(name) = self.nodes[node].name
        {
            return Ok(FactBytesMatch::Found(inspect(name.as_bytes())));
        }
        Ok(FactBytesMatch::Absent)
    }
}

fn build_depth_chain_plan(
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

fn default_test_caps() -> ProviderCapabilities {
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

fn mk_facts(kind: u16, start: u32, end: u32) -> NodeFacts {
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

fn make_eval_session<'a, E, T>(eval: &'a E, tree: &'a T) -> E::Session<'a, T>
where
    E: EvaluatorServicePort,
    T: SyntaxTreeServicePort + 'a,
{
    E::Session::from((eval, tree))
}

fn build_depth_chain_tree(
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

#[test]
fn r2_05_depth_2000_chain_anc_pool_is_linear_with_exact_parent_semantics() {
    // Depth-2,000 chain of nested blocks (even depths = K_BLOCK, odd depths = K_DELETE),
    // each carrying a leaf K_NAME("x"), with `ancestor_count(n, K_BLOCK) >= 500`.
    // Verifies O(D) total storage across BOTH index anc_pool AND session/result anc_counts (R3.06).
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_BLOCK: u16 = 3;
    const K_DELETE: u16 = 4;
    const K_NAME: u16 = 5;
    const DEPTH: usize = 2_000;

    let plan = build_depth_chain_plan(K_MODULE, K_ALIAS, K_BLOCK, K_DELETE, K_NAME);
    let comp = compiler::factory::new(Off);
    let prog = comp
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile depth-2000 keyed descendant plan");

    let tree = build_depth_chain_tree(K_MODULE, K_ALIAS, K_BLOCK, K_DELETE, K_NAME, DEPTH);
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = super::super::MatcherSessionService::from((
        &matcher,
        &mut scratch,
        &tree,
        QuietMatcherObserver,
    ));
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = crate::direct_match::schema::hit_slab::HitSlab::new();
    let src = vec![b'x'; 4_000];
    let mut step = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(0, RootTokenCache::Direct);
    let mut target = MatchTarget {
        step: &mut step,
        hits: &mut hits,
    };
    session
        .match_root(
            &mut target,
            ClauseId(0),
            0,
            tree.node(0),
            &prog.body.clauses[0],
        )
        .expect("match_root succeeds");

    let idx_pool_len = session.state.desc_index.slots[0].anc_pool.len();
    assert!(
        idx_pool_len <= 2_500,
        "R2.05: index anc_pool must be O(D) parent-linked (<= 2,500), got {idx_pool_len}"
    );
    let session_anc_peak = session.state.anc_pool_peak;
    assert!(
        session_anc_peak <= 2_500,
        "R3.06: session anc_pool peak must be O(D) (<= 2,500, NOT Theta(D^2)), got {session_anc_peak}"
    );
    assert_eq!(
        hits.len(),
        DEPTH / 2,
        "exact parent guard must match only the 1,000 leaves under K_BLOCK, rejecting 1,000 under K_DELETE"
    );
    let retained_entries: usize = hits
        .headers()
        .iter()
        .map(|hdr| usize::from(hdr.anc_len))
        .sum();
    assert_eq!(
        retained_entries,
        DEPTH / 2,
        "R3.06: retained hit ancestor entries must be O(D) (1,000, NOT Theta(D^2) ~500,000)"
    );

    let eval_svc = evaluator::factory::new(
        crate::direct_match::concepts::flow_reachability::factory::new(Off),
        Off,
    );
    let eval_session = make_eval_session(&eval_svc, &tree);
    let evaluated = eval_session
        .evaluate(
            &prog,
            FileContext::from("depth.py"),
            SourceBytes(&src),
            &mut hits,
        )
        .expect("evaluate depth-2000 ancestor_count hits");
    // Even levels 0, 2, ..., 1998 have 1, 2, ..., 1000 K_BLOCK ancestors respectively;
    // those with >= 500 are levels 2*499 ..= 2*999 => 501 exact matches.
    assert_eq!(
        evaluated.len(),
        501,
        "R3.06: ancestor_count(n, K_BLOCK) >= 500 must select exact 501 deep leaves"
    );
}
