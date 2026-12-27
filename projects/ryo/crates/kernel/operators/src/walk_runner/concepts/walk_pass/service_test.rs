//! Unit proof for `WalkPassServicePort`.

use super::factory;
use super::interface::{WalkPassServicePort, WalkPassSessionServicePort as _};
use super::types::WalkPassInput;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::{
    compiler, evaluator, flow_reachability, matcher, screener, token_roots, trie_dispatch,
};
use crate::direct_match::schema::{FileContext, SourceBytes};
use crate::walk_runner::types::{WalkPhase, WalkProfile};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, FlowRegion, RawComment, ScopedAnnotation, SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks,
    TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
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

struct NoopPolicy;

impl PolicyServicePort for NoopPolicy {
    type Facts = ();

    fn prepare(&self, _source: ByteSlice<'_>, _annotations: &[ScopedAnnotation], _facts: &mut ()) {}

    fn decide(&self, _facts: &Self::Facts, _request: SuppressionRequest<'_>) -> Disposition {
        Disposition::Publish
    }
}

fn check(mut subject: impl WalkPassServicePort) {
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
            },
            &[],
        )
        .expect("empty program compiles");
    assert_eq!(
        subject.screen_file(&program, FileContext::from("a.rs"), SourceBytes(b"")),
        Flag::Lowered
    );
    assert_eq!(subject.file_flags().needs_tokens, Flag::Lowered);
    assert_eq!(
        subject.mark_hit_rules_with_spans(&program, &[]),
        Flag::Lowered
    );
}

#[test]
fn walk_pass_screens_empty_program_and_reports_flags() {
    let policy = NoopPolicy;
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let sc = screener::factory::new(eval, Off);
    let tr = token_roots::factory::new(Off);
    check(factory::new(sc, tr, Off));
}

#[derive(Clone, Copy)]
enum FaultyWalkMode {
    ExtraLeave,
    MismatchedNode,
}

struct FaultyTree {
    mode: FaultyWalkMode,
}

struct FaultyWalk<'a, V> {
    tree: &'a FaultyTree,
    visitor: &'a mut V,
}

impl<'a, V: PreorderVisitorServicePort<usize> + 'a> From<(&'a FaultyTree, &'a mut V)>
    for FaultyWalk<'a, V>
{
    fn from((tree, visitor): (&'a FaultyTree, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for FaultyWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let root_facts = self.tree.node(0);
        let decision = self.visitor.enter(0, root_facts)?;
        assert_eq!(
            decision,
            ryo_language::walk::concepts::syntax_tree::schema::WalkDecision::Descend
        );
        match self.tree.mode {
            FaultyWalkMode::ExtraLeave => {
                self.visitor.leave(0);
                self.visitor.leave(0);
            }
            FaultyWalkMode::MismatchedNode => {
                self.visitor.leave(99);
            }
        }
        Ok(())
    }
}

impl SyntaxTreeServicePort for FaultyTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FaultyWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> usize {
        0
    }
    fn node(&self, _node: usize) -> NodeFacts {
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
    fn node_kind(&self, _node: usize) -> KindBits {
        KindBits(1)
    }
    fn with_fact_bytes<R>(
        &self,
        _node: usize,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Ok(FactBytesMatch::Absent)
    }
    fn is_leaf(&self, _node: usize) -> Flag {
        Flag::Lowered
    }
    fn sibling_edges(&self, _node: usize) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn operator(&self, _node: usize) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, _node: usize, _out: &mut Vec<usize>) {}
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
    fn fact(&self, _node: usize, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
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
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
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
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }
    fn flow_region(&self, _entry: usize) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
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
}

fn drive_faulty_pass<P, M, Td>(
    pass_svc: &mut P,
    matcher_svc: &mut M,
    trie_svc: &mut Td,
    program: &crate::direct_match::schema::DirectProgram,
    tree: &FaultyTree,
) -> Result<(), WalkError>
where
    P: WalkPassServicePort,
    M: matcher::interface::MatcherServicePort,
    Td: trie_dispatch::interface::TrieDispatchServicePort,
{
    let mut matcher_sess = M::Session::from((matcher_svc, tree));
    let mut trie_sess = Td::Session::from((trie_svc, tree));
    let mut profile = WalkProfile::Quiet;
    let mut sess = P::Session::from((
        pass_svc,
        tree,
        &mut matcher_sess,
        &mut trie_sess,
        WalkPassInput {
            program,
            source: SourceBytes(b"abcd"),
            profile: &mut profile,
        },
    ));
    let tok_plan = sess.prepare_emit(program);
    let mut hits = crate::direct_match::schema::hit_slab::HitSlab::new();
    let mut flushed_hits = 0_usize;
    sess.execute_pass(WalkPhase::Emit, tok_plan, &mut hits, |chunk| {
        flushed_hits += chunk.len();
        Ok(())
    })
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
            },
            &[plan],
        )
        .expect("compile plan");
    let policy = NoopPolicy;
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let sc = screener::factory::new(eval, Off);
    let tr = token_roots::factory::new(Off);
    let mut pass_svc = factory::new(sc, tr, Off);
    assert_eq!(
        pass_svc.screen_file(&program, FileContext::from("f.rs"), SourceBytes(b"abcd")),
        Flag::Raised
    );
    let tree = FaultyTree { mode };
    let mut matcher_svc = matcher::factory::new(Off);
    let mut trie_svc = trie_dispatch::factory::new(Off);
    drive_faulty_pass(
        &mut pass_svc,
        &mut matcher_svc,
        &mut trie_svc,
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
