//! Focused proof that token-pruned subtrees receive `WalkDecision::DescendStructuralOnly`
//! and prune non-interested kinds via `PreorderVisitorServicePort::structural_interest`.

use super::super::super::factory;
use super::super::super::interface::{WalkPassServicePort, WalkPassSessionServicePort as _};
use super::super::super::types::{WalkPassInput, WalkPassScratch, WalkPassSessionBind};
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::decision_dag::interface::DecisionDagServicePort;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::matcher::interface::MatcherServicePort;
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use crate::direct_match::schema::{DirectProgram, FileContext, WalkObserver};
use crate::walk_runner::types::WalkPhase;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FieldChild, FileSemanticSummary, NodeFacts, NodeInterest,
    NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxFactBytes, SyntaxToken, TokenKindMasks, TokenProbe, TokenSelection, TokenSignificance,
    WalkDecision,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, FieldCode, Flag, GrammarClosure, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::cell::RefCell;

struct SiblingNode {
    kind: KindBits,
    span: ByteSpan,
    leaf: Flag,
    subtree_end: usize,
    tokens: Vec<SyntaxToken>,
}

struct TokenPruneTree {
    nodes: Vec<SiblingNode>,
    decisions: RefCell<Vec<(usize, WalkDecision)>>,
    visited: RefCell<Vec<usize>>,
    root_ignored_active: RefCell<NodeInterest>,
    root_ignored_structural: RefCell<NodeInterest>,
}

struct TokenPruneWalk<'a, V>(&'a TokenPruneTree, &'a mut V);

impl<'a, V: PreorderVisitorServicePort<usize> + 'a> From<(&'a TokenPruneTree, &'a mut V)>
    for TokenPruneWalk<'a, V>
{
    fn from((tree, visitor): (&'a TokenPruneTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

struct RecordingProxy<'a, V> {
    tree: &'a TokenPruneTree,
    inner: &'a mut V,
}

impl<V: PreorderVisitorServicePort<usize>> PreorderVisitorServicePort<usize>
    for RecordingProxy<'_, V>
{
    fn interest(&self, kind: KindBits) -> NodeInterest {
        self.inner.interest(kind)
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        self.inner.structural_interest(kind)
    }

    fn enter(&mut self, node: usize, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        if node == 0 {
            *self.tree.root_ignored_active.borrow_mut() = self.inner.interest(IGNORED_KIND);
            *self.tree.root_ignored_structural.borrow_mut() =
                self.inner.structural_interest(IGNORED_KIND);
        }
        self.tree.visited.borrow_mut().push(node);
        let decision = self.inner.enter(node, facts)?;
        self.tree.decisions.borrow_mut().push((node, decision));
        Ok(decision)
    }

    fn enter_ancestor(&mut self, node: usize, kind: KindBits) -> Result<WalkDecision, WalkError> {
        self.inner.enter_ancestor(node, kind)
    }

    fn leave(&mut self, node: usize) {
        self.inner.leave(node);
    }

    fn visit_leaf(&mut self, node: usize, facts: NodeFacts) -> Result<(), WalkError> {
        self.tree.visited.borrow_mut().push(node);
        self.inner.visit_leaf(node, facts)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for TokenPruneWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let tree = self.0;
        let mut proxy = RecordingProxy {
            tree,
            inner: self.1,
        };
        let nodes = &tree.nodes;
        let mut leaves: Vec<(usize, usize, Flag)> = Vec::new();
        let mut struct_depth = 0_usize;
        let mut idx = 0_usize;
        while idx < nodes.len() || !leaves.is_empty() {
            if leaves.last().is_some_and(|&(end, _, _)| end <= idx)
                && let Some((_, node, structural)) = leaves.pop()
            {
                if structural == Flag::Raised {
                    struct_depth = struct_depth.saturating_sub(1_usize);
                }
                proxy.leave(node);
                continue;
            }
            let Some(entry) = nodes.get(idx) else {
                break;
            };
            let end = entry
                .subtree_end
                .clamp(idx.saturating_add(1_usize), nodes.len());
            let interest = if struct_depth > 0_usize {
                proxy.structural_interest(entry.kind)
            } else {
                proxy.interest(entry.kind)
            };
            let facts = NodeFacts {
                kind: entry.kind,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: entry.span,
            };
            idx = match interest {
                NodeInterest::SkipSubtree => end,
                NodeInterest::DescendOnly => {
                    if entry.leaf == Flag::Lowered {
                        idx.saturating_add(1_usize)
                    } else {
                        end
                    }
                }
                NodeInterest::AncestorsOnly if entry.leaf == Flag::Raised => end,
                NodeInterest::Visit if entry.leaf == Flag::Raised => {
                    proxy.visit_leaf(idx, facts)?;
                    end
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let dec = if interest == NodeInterest::AncestorsOnly {
                        proxy.enter_ancestor(idx, entry.kind)?
                    } else {
                        proxy.enter(idx, facts)?
                    };
                    match dec {
                        WalkDecision::Descend => {
                            leaves.push((end, idx, Flag::Lowered));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::DescendStructuralOnly => {
                            struct_depth = struct_depth.saturating_add(1_usize);
                            leaves.push((end, idx, Flag::Raised));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::SkipSubtree => end,
                    }
                }
            };
        }
        Ok(())
    }
}

impl SyntaxTreeServicePort for TokenPruneTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TokenPruneWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> usize {
        0
    }
    fn node(&self, node: usize) -> NodeFacts {
        NodeFacts {
            kind: self.nodes[node].kind,
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: self.nodes[node].span,
        }
    }
    fn node_kind(&self, node: usize) -> KindBits {
        self.nodes[node].kind
    }
    fn fact_bytes(
        &self,
        _node: usize,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Ok(SyntaxFactBytes::Absent)
    }
    fn is_leaf(&self, node: usize) -> Flag {
        self.nodes[node].leaf
    }
    fn sibling_edges(&self, _: usize) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn operator(&self, _: usize) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, _: usize, _: &mut Vec<usize>) {}
    fn field_children(&self, _: usize, _: FieldCode, _: &mut Vec<usize>) {}
    fn field_child(&self, _: usize, _: FieldCode) -> FieldChild<usize> {
        FieldChild::Absent
    }
    fn tokens(&self, node: usize, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        for &tok in &self.nodes[node].tokens {
            if selection[TokenProbe {
                kind: tok.kind,
                significance: tok.significance,
            }] == Flag::Raised
            {
                out.push(tok);
            }
        }
    }
    fn span_tokens(
        &self,
        node: usize,
        _: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        self.tokens(node, selection, out);
    }
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        for node in &self.nodes {
            for &tok in &node.tokens {
                if selection[TokenProbe {
                    kind: tok.kind,
                    significance: tok.significance,
                }] == Flag::Raised
                {
                    out.push(tok);
                }
            }
        }
    }
    fn fact(&self, _: usize, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn token_fact(
        &self,
        _: usize,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, _: &mut Vec<ByteSpan>) {}
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Raised
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn scoped_directives(&self, _: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut Vec<usize>) {}
    fn flow_region(&self, _: usize) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_edge(&self, _: usize, _: SemanticEdge) -> NodeLookup<usize> {
        NodeLookup::Absent
    }
    fn semantic_edge_with_ancestors(
        &self,
        _: usize,
        _: SemanticEdge,
        _: &mut Vec<usize>,
    ) -> NodeLookup<usize> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _: usize, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

const IGNORED_KIND: KindBits = KindBits(3);

fn drive_token_prune<P, M, Td>(
    pass_svc: &P,
    pass_scratch: &mut WalkPassScratch,
    matcher_svc: &M,
    trie_svc: &Td,
    program: &DirectProgram,
    source: SourceBytes<'_>,
    tree: &TokenPruneTree,
) -> usize
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
{
    let mut matcher_scratch = matcher_svc.new_scratch();
    let mut matcher_sess = M::Session::from((matcher_svc, &mut matcher_scratch, tree));
    let mut trie_scratch = trie_svc.new_scratch();
    let mut trie_sess = Td::Session::from((trie_svc, &mut trie_scratch, tree));
    let mut observer = WalkObserver::Quiet;
    let mut sess = P::Session::from(WalkPassSessionBind {
        owner: pass_svc,
        scratch: pass_scratch,
        tree,
        matcher: &mut matcher_sess,
        decision_dag: &mut trie_sess,
        input: WalkPassInput {
            program,
            source,
            observer: &mut observer,
        },
        on_chunk: |_: &mut MatchedHits<usize>| Ok(()),
    });
    let tok_plan_res = sess.prepare_emit(program);
    assert_eq!(
        tok_plan_res.check_tokens,
        Flag::Raised,
        "token-root rule must enable check_tokens"
    );
    let mut hits = MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    };
    sess.execute_pass(WalkPhase::Emit, tok_plan_res, &mut hits)
        .expect("walk pass succeeds");
    hits.headers.len()
}

fn build_token_prune_program(
    block_kind: KindBits,
    wanted_kind: KindBits,
    tok_kind: KindBits,
) -> DirectProgram {
    let tok_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![tok_kind],
                tests: vec![StructuralTest::Source(WordText::from("hit"))],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![block_kind],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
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
    let ast_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![wanted_kind],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let closures = [
        GrammarClosure {
            root: 0_u16,
            children: vec![1_u16],
            descendants: vec![1_u16, 2_u16, 3_u16],
        },
        GrammarClosure {
            root: 1_u16,
            children: vec![2_u16, 3_u16],
            descendants: vec![2_u16, 3_u16],
        },
        GrammarClosure {
            root: 2_u16,
            children: Vec::new(),
            descendants: Vec::new(),
        },
        GrammarClosure {
            root: 3_u16,
            children: Vec::new(),
            descendants: Vec::new(),
        },
    ];
    let comp = compiler::factory::new(Off);
    comp.compile_with_capabilities(
        &closures,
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
        },
        &[tok_plan, ast_plan],
    )
    .expect("compile token + ast plans")
}

fn build_token_prune_tree(
    root_kind: KindBits,
    block_kind: KindBits,
    wanted_kind: KindBits,
    ignored_kind: KindBits,
    tok_kind: KindBits,
) -> TokenPruneTree {
    TokenPruneTree {
        nodes: vec![
            SiblingNode {
                kind: root_kind,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(12),
                },
                leaf: Flag::Lowered,
                subtree_end: 6,
                tokens: Vec::new(),
            },
            SiblingNode {
                kind: block_kind,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(6),
                },
                leaf: Flag::Lowered,
                subtree_end: 3,
                tokens: vec![SyntaxToken {
                    kind: tok_kind,
                    field: FieldCode::NO_FIELD,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(3),
                    },
                    significance: TokenSignificance::Significant,
                }],
            },
            SiblingNode {
                kind: ignored_kind,
                span: ByteSpan {
                    start: Offset(3),
                    end: Offset(6),
                },
                leaf: Flag::Raised,
                subtree_end: 3,
                tokens: Vec::new(),
            },
            SiblingNode {
                kind: block_kind,
                span: ByteSpan {
                    start: Offset(6),
                    end: Offset(12),
                },
                leaf: Flag::Lowered,
                subtree_end: 6,
                tokens: Vec::new(),
            },
            SiblingNode {
                kind: wanted_kind,
                span: ByteSpan {
                    start: Offset(6),
                    end: Offset(9),
                },
                leaf: Flag::Raised,
                subtree_end: 5,
                tokens: Vec::new(),
            },
            SiblingNode {
                kind: ignored_kind,
                span: ByteSpan {
                    start: Offset(9),
                    end: Offset(12),
                },
                leaf: Flag::Raised,
                subtree_end: 6,
                tokens: Vec::new(),
            },
        ],
        decisions: RefCell::new(Vec::new()),
        visited: RefCell::new(Vec::new()),
        root_ignored_active: RefCell::new(NodeInterest::SkipSubtree),
        root_ignored_structural: RefCell::new(NodeInterest::Visit),
    }
}

#[test]
fn token_pruned_subtree_returns_descend_structural_only_and_prunes_via_structural_interest() {
    let root_kind = KindBits(0);
    let block_kind = KindBits(1);
    let wanted_kind = KindBits(2);
    let ignored_kind = KindBits(3);
    let tok_kind = KindBits(10);

    let program = build_token_prune_program(block_kind, wanted_kind, tok_kind);
    let source = b"hit_xx_cold_";
    let tree = build_token_prune_tree(root_kind, block_kind, wanted_kind, ignored_kind, tok_kind);

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let sc = screener::factory::new(eval, Off);
    let tr = token_roots::factory::new(Off);
    let pass_svc = factory::new(sc, tr, Off);
    let mut pass_scratch = pass_svc.new_scratch();
    assert_eq!(
        pass_svc.screen_file(
            &mut pass_scratch,
            &program,
            FileContext::from("sample.src"),
            SourceBytes(source),
        ),
        Flag::Raised
    );
    let matcher_svc = matcher::factory::new(Off);
    let trie_svc = decision_dag::factory::new(Off);
    let hit_count = drive_token_prune(
        &pass_svc,
        &mut pass_scratch,
        &matcher_svc,
        &trie_svc,
        &program,
        SourceBytes(source),
        &tree,
    );

    assert_eq!(
        *tree.root_ignored_active.borrow(),
        NodeInterest::Visit,
        "global active interest must visit ignored_kind while check_tokens is active"
    );
    assert_eq!(
        *tree.root_ignored_structural.borrow(),
        NodeInterest::SkipSubtree,
        "structural_interest must prune ignored_kind"
    );
    let decisions = tree.decisions.borrow();
    assert!(
        decisions.contains(&(1, WalkDecision::Descend)),
        "hot block overlapping active_tok_spans must receive Descend: {decisions:?}"
    );
    assert!(
        decisions.contains(&(3, WalkDecision::DescendStructuralOnly)),
        "cold sibling block outside active_tok_spans must receive DescendStructuralOnly: {decisions:?}"
    );
    let visited = tree.visited.borrow();
    assert!(
        visited.contains(&2),
        "ignored node inside hot block is visited under active interest"
    );
    assert!(
        visited.contains(&4),
        "wanted node inside cold block must still be visited under structural_interest"
    );
    assert!(
        !visited.contains(&5),
        "ignored node inside cold block must be pruned via structural_interest: {visited:?}"
    );
    assert_eq!(
        hit_count, 2,
        "both the token-root hit in hot block and AST hit in cold block must fire"
    );
}
