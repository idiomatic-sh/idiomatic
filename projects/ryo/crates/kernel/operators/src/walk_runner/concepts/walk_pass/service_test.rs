//! Unit proof for `WalkPassServicePort`.

use super::factory;
use super::interface::{WalkPassServicePort, WalkPassSessionServicePort as _};
use super::service;
use super::types::{PassInput, PassScratch, PassSessionBind};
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
    UNSUPPORTED_TOKEN_KIND_MASKS,
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
    WalkDecision,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchValue, Navigation, Seal,
    StructuralEdge, StructuralMatch,
};
use ryo_relations::cells::types::Integer;

mod token_pruning;

fn check(subject: &impl WalkPassServicePort) {
    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(
            &[],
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
            &[],
        )
        .expect("empty program compiles");
    let mut scratch = subject.new_scratch();
    assert_eq!(
        subject.screen_file(
            &mut scratch,
            &program,
            FileContext::from("a.src"),
            SourceBytes(b""),
        ),
        Flag::Lowered
    );
    assert_eq!(subject.file_flags(&scratch).needs_tokens, Flag::Lowered);
    assert_eq!(
        subject.mark_hit_rules_with_spans(&mut scratch, &program, &[]),
        Flag::Lowered
    );
}

#[test]
fn walk_pass_screens_empty_program_and_reports_flags() {
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let sc = screener::factory::new(eval, Off);
    let tr = token_roots::factory::new(Off);
    check(&factory::new(sc, tr, Off));
}

#[derive(Clone, Copy)]
enum FaultyWalkMode {
    ExtraLeave,
    MismatchedNode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FaultyNode(usize);

struct FaultyTree {
    mode: FaultyWalkMode,
}

struct FaultyWalk<'a, V> {
    tree: &'a FaultyTree,
    visitor: &'a mut V,
}

impl<'a, V: PreorderVisitorServicePort<FaultyNode> + 'a> From<(&'a FaultyTree, &'a mut V)>
    for FaultyWalk<'a, V>
{
    fn from((tree, visitor): (&'a FaultyTree, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<V: PreorderVisitorServicePort<FaultyNode>> PreorderWalkServicePort for FaultyWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let root_facts = self.tree.node(FaultyNode(0));
        let decision = self.visitor.enter(FaultyNode(0), root_facts)?;
        assert_eq!(decision, WalkDecision::Descend);
        match self.tree.mode {
            FaultyWalkMode::ExtraLeave => {
                self.visitor.leave(FaultyNode(0));
                self.visitor.leave(FaultyNode(0));
            }
            FaultyWalkMode::MismatchedNode => {
                self.visitor.leave(FaultyNode(99));
            }
        }
        Ok(())
    }
}

impl SyntaxTreeServicePort for FaultyTree {
    type Node = FaultyNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FaultyWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        FaultyNode(0)
    }
    fn node(&self, _node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(1),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset(0),
                end: Offset(4),
            },
            tag: OperatorTag::Absent,
        }
    }
    fn node_kind(&self, _node: Self::Node) -> KindBits {
        KindBits(1)
    }
    fn fact_bytes(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Ok(SyntaxFactBytes::Absent)
    }
    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Lowered
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, _node: Self::Node, _out: &mut NodeList<Self::Node>) {}
    fn field_children(
        &self,
        _node: Self::Node,
        _field: FieldCode,
        _out: &mut NodeList<Self::Node>,
    ) {
    }
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn span_tokens(
        &self,
        _node: Self::Node,
        _span: ByteSpan,
        _selection: TokenSelection,
        _out: &mut SyntaxTokenList,
    ) {
    }
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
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
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
    }
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}
    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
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
}

fn drive_faulty_pass<P, M, Td>(
    pass_svc: &P,
    pass_scratch: &mut PassScratch,
    matcher_svc: &M,
    trie_svc: &Td,
    program: &DirectProgram,
    tree: &FaultyTree,
) -> Result<(), WalkError>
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
    let mut flushed_hits = 0_usize;
    let mut sess = P::Session::from(PassSessionBind {
        owner: pass_svc,
        scratch: pass_scratch,
        tree,
        matcher: &mut matcher_sess,
        decision_dag: &mut trie_sess,
        input: PassInput {
            program,
            source: SourceBytes(b"abcd"),
            observer: &mut observer,
        },
        on_chunk: |chunk: &mut MatchedHits<FaultyNode>| {
            flushed_hits += chunk.headers.len();
            Ok(())
        },
    });
    let tok_plan = sess.prepare_emit(program);
    let mut hits = MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    };
    sess.execute_pass(WalkPhase::Emit, tok_plan, &mut hits)
}

fn run_faulty_walk(mode: FaultyWalkMode) -> Result<(), WalkError> {
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(1)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::AncestorCount(Count(0), vec![KindBits(1)]),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(Integer::from(1_i64)),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(
            &[],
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
            &[plan],
        )
        .expect("compile plan");
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let sc = screener::factory::new(eval, Off);
    let tr = token_roots::factory::new(Off);
    let pass_svc = factory::new(sc, tr, Off);
    let mut pass_scratch = pass_svc.new_scratch();
    assert_eq!(
        pass_svc.screen_file(
            &mut pass_scratch,
            &program,
            FileContext::from("f.src"),
            SourceBytes(b"abcd"),
        ),
        Flag::Raised
    );
    let tree = FaultyTree { mode };
    let matcher_svc = matcher::factory::new(Off);
    let trie_svc = decision_dag::factory::new(Off);
    drive_faulty_pass(
        &pass_svc,
        &mut pass_scratch,
        &matcher_svc,
        &trie_svc,
        &program,
        &tree,
    )
}

#[test]
fn r6_15_walk_pass_unbalanced_leave_and_mismatched_ancestor_fail_loudly_in_release() {
    assert_eq!(
        run_faulty_walk(FaultyWalkMode::ExtraLeave),
        Err(WalkError::Library),
        "R6.15: extra leave underflowing walk_depth/ancestors must return Err(WalkError::Library)"
    );
    assert_eq!(
        run_faulty_walk(FaultyWalkMode::MismatchedNode),
        Err(WalkError::Library),
        "R6.15: leave with mismatched node must return Err(WalkError::Library)"
    );
}

#[test]
fn spatial_set_cache_borrows_single_present_kind_zero_copy_and_dedups_active_subsets() {
    service::assert_spatial_set_cache_dedup();
}
