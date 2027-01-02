//! Unit proofs for `TokenRootsService`.

use super::factory;
use super::interface::{
    ClauseIdList, FlatTokenInput, LineBucketQuery, LineBucketSlot, LineQueryNumber,
    RootScanHitList, RootScanInput, TokenRootsServicePort, TokenRootsSessionServicePort as _,
};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::screener::types::{ActiveScreenView, TokenRootPlan};
use crate::direct_match::concepts::vm_fused::schema::ChunkPrefilter;
use crate::direct_match::concepts::vm_ir::schema::{BitWord, ClauseId, SourceBytes};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    KindMask, NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};

const fn test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

fn check(subject: &impl TokenRootsServicePort) {
    let mut scratch = subject.new_scratch();
    subject.reset_file(&mut scratch);
    let comp = compiler::factory::new(Off);
    let empty = comp
        .compile_with_capabilities(&[], test_caps(), &[])
        .expect("empty program compiles");
    let mut out = ClauseIdList(Vec::new());
    subject
        .collect_line_bucket(
            LineBucketQuery {
                program: &empty,
                slot: LineBucketSlot::Current,
                live_chunks: &[],
                bytes: SourceBytes(b""),
                line_number: LineQueryNumber::None,
            },
            &mut out,
        )
        .expect("empty line bucket collects cleanly");
    assert!(out.0.is_empty());
}

#[test]
fn token_roots_service_initializes_empty_program_cleanly() {
    let service = factory::new(Off);
    check(&service);
    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(&[], test_caps(), &[])
        .expect("empty program compiles");
    assert!(program.body.node_token_dispatch.is_empty());
    assert!(program.body.node_any_token_dispatch.exact.map.is_empty());
    assert!(program.body.node_any_token_dispatch.regex_chunks.is_empty());
    assert!(
        program
            .body
            .node_any_token_dispatch
            .min_len
            .entries
            .is_empty()
    );
    assert!(
        program
            .body
            .node_any_token_dispatch
            .exclude_prefixes
            .entries
            .is_empty()
    );
    assert!(
        program
            .body
            .node_any_token_dispatch
            .exact_line
            .map
            .is_empty()
    );
    assert!(
        program
            .body
            .node_any_token_dispatch
            .owner_kind
            .map
            .is_empty()
    );
    assert!(program.body.node_any_token_dispatch.kind_only.is_empty());
}

#[test]
fn fused_bucket_preserves_unicode_case_fold_kelvin_and_long_s() {
    let make_plan = |pat: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(1)],
                tests: vec![StructuralTest::Matches(WordText::from(pat.to_owned()))],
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

    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(
            &[],
            test_caps(),
            &[make_plan(r"(?i)\bclick\b"), make_plan(r"(?i)\bpass\b")],
        )
        .expect("compile fused bucket");
    let bucket = program
        .body
        .flat_token_dispatch
        .get(1)
        .expect("kind 1 flat token bucket");
    let chunks = &bucket.regex_chunks;
    assert!(
        !chunks.is_empty(),
        "case-insensitive k/s rules must compile into fused regex chunks"
    );
    assert!(
        chunks
            .iter()
            .all(|chunk| matches!(chunk.prefilter, ChunkPrefilter::AsciiCaseInsensitive(_))),
        "case-insensitive k/s rules must use SIMD AhoCorasick prefilter with Unicode fold sentinels"
    );
    let kelvin_hay = "clic\u{212a}".as_bytes();
    let long_s_hay = "pa\u{017f}s".as_bytes();
    let miss_hay = "unrelated".as_bytes();
    let matches_any = |hay: &[u8]| {
        chunks.iter().any(|chunk| {
            let pre_ok = match &chunk.prefilter {
                ChunkPrefilter::None => true,
                ChunkPrefilter::AsciiCaseInsensitive(ac) => ac.0.is_match(hay),
            };
            pre_ok && chunk.set.0.is_match(hay)
        })
    };
    assert!(
        matches_any(kelvin_hay),
        "U+212A Kelvin sign must match (?i)click"
    );
    assert!(matches_any(long_s_hay), "U+017F long-s must match (?i)pass");
    assert!(!matches_any(miss_hay), "unrelated text must not match");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct StubNode(u32);

struct StubTree {
    node_tokens: Vec<SyntaxToken>,
    file_tokens: Vec<SyntaxToken>,
}

struct StubWalk<'a, V>(&'a StubTree, &'a mut V);

impl<'a, V> From<(&'a StubTree, &'a mut V)> for StubWalk<'a, V> {
    fn from((t, v): (&'a StubTree, &'a mut V)) -> Self {
        Self(t, v)
    }
}

impl<V: PreorderVisitorServicePort<StubNode>> PreorderWalkServicePort for StubWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let StubWalk(_tree, _visitor) = self;
        Ok(())
    }
}

impl SyntaxTreeServicePort for StubTree {
    type Node = StubNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = StubWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        StubNode(0)
    }
    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Raised
    }
    fn node(&self, _node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(2),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset(0),
                end: Offset(0),
            },
            tag: OperatorTag::Absent,
        }
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }
    fn children(&self, _node: Self::Node, out: &mut NodeList<Self::Node>) {
        out.0.clear();
    }
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }
    fn field_children(&self, _node: Self::Node, _field: FieldCode, out: &mut NodeList<Self::Node>) {
        out.0.clear();
    }
    fn tokens(&self, _node: Self::Node, _sel: TokenSelection, out: &mut SyntaxTokenList) {
        out.0.clear();
        out.0.extend_from_slice(&self.node_tokens);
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
    fn file_tokens(&self, _sel: TokenSelection, out: &mut SyntaxTokenList) {
        out.0.clear();
        out.0.extend_from_slice(&self.file_tokens);
    }
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn fact(&self, _node: Self::Node, _prop: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn fact_bytes(
        &self,
        _node: Self::Node,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Ok(SyntaxFactBytes::Absent)
    }
    fn token_fact(
        &self,
        _owner: Self::Node,
        _tok: SyntaxToken,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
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
    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        out.0.clear();
    }
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
}

fn check_mode_transitions<S: TokenRootsServicePort>(svc: &S) {
    // Clause 0: flat token-root regex on kind 1 (`flat_only_[0-9]+`, compiles to `regex_chunks`).
    let flat_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(1)],
                tests: vec![StructuralTest::Matches(WordText::from(
                    r"flat_only_[0-9]+".to_owned(),
                ))],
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
    // Clause 1: AST-owned token-root regex on kind 1 (`node_only_[0-9]+`) with `parent(kind 2)`.
    let node_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(1)],
                tests: vec![StructuralTest::Matches(WordText::from(
                    r"node_only_[0-9]+".to_owned(),
                ))],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Local,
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

    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(&[], test_caps(), &[flat_plan, node_plan])
        .expect("compile mixed flat + node regex program");
    assert!(
        program.body.node_any_token_dispatch.regex_chunks.is_empty(),
        "test specifically exercises `has_any_bucket == false`"
    );
    assert!(
        !program.body.flat_token_dispatch[1].regex_chunks.is_empty(),
        "flat clause must compile into `flat_token_dispatch[1].regex_chunks`"
    );
    assert!(
        !program.body.node_token_dispatch[1].regex_chunks.is_empty(),
        "node clause must compile into `node_token_dispatch[1].regex_chunks`"
    );

    let src = b"flat_only_1 node_only_1";
    let flat_tok = SyntaxToken {
        kind: KindBits(1),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset(0),
            end: Offset(11),
        },
        significance: TokenSignificance::Significant,
    };
    let node_tok = SyntaxToken {
        kind: KindBits(1),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset(12),
            end: Offset(23),
        },
        significance: TokenSignificance::Significant,
    };
    let tree = StubTree {
        node_tokens: vec![flat_tok, node_tok],
        file_tokens: vec![flat_tok, node_tok],
    };

    let mut scratch = svc.new_scratch();
    let mut line_starts = Vec::new();
    let mut hits = RootScanHitList(Vec::new());
    let mut owner_mask = KindMask::EMPTY;
    owner_mask.extend([KindBits(2)]);
    let token_plan = TokenRootPlan {
        check_tokens: Flag::Raised,
        selection: TokenSelection::All,
        needs_anc_mask: Flag::Lowered,
        all_owners_eligible: Flag::Lowered,
        owner_kind_mask: owner_mask,
        has_flat_tokens: Flag::Raised,
        flat_selection: TokenSelection::All,
    };
    let node_only_admitted = [Flag::Lowered, Flag::Raised];
    let node_only_bits = [BitWord(0b10_u64)];
    let active_node_only = ActiveScreenView {
        admitted: &node_only_admitted,
        admitted_bits: &node_only_bits,
        active_token_roots: &[ClauseId(1)],
        active_flat_token_roots: &[],
        exclude_hit_spans: &[],
        has_exclude_hit_spans: Flag::Lowered,
        exclude_rule_hits: &[],
        has_exclude_rule_hits: Flag::Lowered,
        kind_flags: &[],
        effective_kind_trie: &[],
        trie_live: &[],
        last_semantic_summary: FileSemanticSummary::Unsupported,
        has_any_active_clauses: Flag::Raised,
    };

    let flat_only_admitted = [Flag::Raised, Flag::Lowered];
    let flat_only_bits = [BitWord(0b01_u64)];
    let active_flat_only = ActiveScreenView {
        admitted: &flat_only_admitted,
        admitted_bits: &flat_only_bits,
        active_token_roots: &[],
        active_flat_token_roots: &[ClauseId(0)],
        exclude_hit_spans: &[],
        has_exclude_hit_spans: Flag::Lowered,
        exclude_rule_hits: &[],
        has_exclude_rule_hits: Flag::Lowered,
        kind_flags: &[],
        effective_kind_trie: &[],
        trie_live: &[],
        last_semantic_summary: FileSemanticSummary::Unsupported,
        has_any_active_clauses: Flag::Raised,
    };

    // Direction A (`eval_flat -> eval_node`):
    // 1. `eval_flat` runs with `admitted = [Lowered, Raised]`, caching 0 live flat chunks for kind 1.
    // 2. `eval_node` runs on the SAME session WITHOUT `reset_file`. Without `ensure_node_mode`,
    //    `eval_node` would read the stale 0-chunk cache and return `[]` instead of `[ClauseId(1)]`.
    {
        let mut session = S::Session::from((svc, &mut scratch, &tree));
        session
            .eval_flat(
                active_node_only,
                FlatTokenInput {
                    program: &program,
                    source: SourceBytes(src),
                    line_starts: &mut line_starts,
                    selection: TokenSelection::All,
                },
                &mut hits,
            )
            .expect("eval_flat with only node clause admitted succeeds");
        assert!(hits.0.is_empty());

        session
            .eval_node(
                active_node_only,
                RootScanInput {
                    program: &program,
                    source: SourceBytes(src),
                    line_starts: &mut line_starts,
                    token_plan,
                    node: StubNode(0),
                    facts: tree.node(StubNode(0)),
                    ancestors: &[],
                },
                &mut hits,
            )
            .expect("eval_node after 0-chunk eval_flat must invalidate cache");
        assert_eq!(
            hits.0.iter().map(|h| h.cid).collect::<Vec<_>>(),
            vec![ClauseId(1)]
        );
    }

    // Direction B (`eval_node -> eval_flat`):
    // 1. `eval_node` runs with `admitted = [Raised, Lowered]`, caching 0 live node chunks for kind 1.
    // 2. `eval_flat` runs on the SAME session WITHOUT `reset_file`. Without `run_flat_tokens`
    //    invalidation, `eval_flat` would read the stale 0-chunk cache and return `[]` instead of `[ClauseId(0)]`.
    svc.reset_file(&mut scratch);
    {
        let mut session = S::Session::from((svc, &mut scratch, &tree));
        session
            .eval_node(
                active_flat_only,
                RootScanInput {
                    program: &program,
                    source: SourceBytes(src),
                    line_starts: &mut line_starts,
                    token_plan,
                    node: StubNode(0),
                    facts: tree.node(StubNode(0)),
                    ancestors: &[],
                },
                &mut hits,
            )
            .expect("eval_node with only flat clause admitted succeeds");
        assert!(hits.0.is_empty());

        session
            .eval_flat(
                active_flat_only,
                FlatTokenInput {
                    program: &program,
                    source: SourceBytes(src),
                    line_starts: &mut line_starts,
                    selection: TokenSelection::All,
                },
                &mut hits,
            )
            .expect("eval_flat after 0-chunk eval_node must invalidate cache");
        assert_eq!(
            hits.0.iter().map(|h| h.cid).collect::<Vec<_>>(),
            vec![ClauseId(0)]
        );
    }
}

#[test]
fn eval_flat_and_eval_node_mode_transitions_do_not_poison_chunk_caches() {
    let svc = factory::new(Off);
    check_mode_transitions(&svc);
}
