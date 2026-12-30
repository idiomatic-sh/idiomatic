//! Unit proofs for `DecisionDagService`.

use super::factory;
use super::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagServicePort,
    DecisionDagSessionServicePort as _, ScopedGuardMask,
};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, CLAUSE_FAST_GATE_EMPTY, ClauseFastGate, ClauseId, SourceBytes, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{
    ClauseSet, KindLut, MultiLeafData, SplitKey, TextHashData, TextTrie, TrieNode,
};
use crate::direct_match::schema::DirectProgram;
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Off;
use rustc_hash::{FxBuildHasher, FxHashMap};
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
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use std::sync::Arc;

mod bounded_fanout;
mod dead_branch_pruning;
mod multi_branch;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TinyNode(usize);

struct TinyWalk;

impl<'a, V: PreorderVisitorServicePort<TinyNode> + 'a> From<(&'a TinyTree, &'a mut V)>
    for TinyWalk
{
    fn from((_tree, _visitor): (&'a TinyTree, &'a mut V)) -> Self {
        Self
    }
}

impl PreorderWalkServicePort for TinyWalk {
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}

struct TinyTree {
    nodes: Vec<NodeFacts>,
    field_child: FieldChild<TinyNode>,
    edges: SiblingEdges,
}

impl SyntaxTreeServicePort for TinyTree {
    type Node = TinyNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TinyWalk
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        TinyNode(0)
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.nodes.get(node.0).copied().unwrap_or(NodeFacts {
            kind: KindBits(0),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            },
            tag: OperatorTag::Absent,
        })
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Raised
    }

    fn children(&self, _node: Self::Node, _out: &mut NodeList<Self::Node>) {}

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        self.field_child
    }

    fn field_children(
        &self,
        _node: Self::Node,
        _field: FieldCode,
        _out: &mut NodeList<Self::Node>,
    ) {
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        self.edges
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn token_fact(
        &self,
        _node: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn fact_bytes(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Ok(SyntaxFactBytes::Absent)
    }

    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}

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

    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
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
}

pub(super) const fn empty_hits<Node>() -> MatchedHits<Node> {
    MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    }
}

pub(super) fn test_clause_set(cids: &[u16]) -> ClauseSet {
    let mut mask0 = 0_u64;
    for &cid in cids {
        mask0 |= 1_u64 << (cid & 63);
    }
    ClauseSet {
        word0: 0,
        mask0,
        extra: Box::new([]),
    }
}

pub(super) fn test_plain_leaf(cids: &[u16]) -> MultiLeafData {
    MultiLeafData {
        clauses: test_clause_set(cids),
        overrides_start: 0,
        overrides_len: 0,
    }
}

pub(super) fn test_text_trie_one(word: &[u8], id: TrieId) -> TextTrie {
    TextTrie::One {
        first_byte: word.first().copied().unwrap_or(0),
        len: u16::try_from(word.len()).expect("test word fits u16"),
        id,
        word: word.to_vec().into_boxed_slice(),
    }
}

pub(super) fn test_text_trie_hash(
    entries: &[(&[u8], TrieId)],
    branch_clauses: ClauseSet,
) -> TextTrie {
    let mut map = FxHashMap::with_capacity_and_hasher(entries.len(), FxBuildHasher);
    let mut min_len = usize::MAX;
    let mut max_len = 0_usize;
    let mut len_mask = 0_u64;
    let mut first_byte = [0_u64; 2];
    let mut last_byte = [0_u64; 2];
    for &(word, id) in entries {
        min_len = min_len.min(word.len());
        max_len = max_len.max(word.len());
        if word.len() < 64 {
            len_mask |= 1_u64 << word.len();
        }
        if let Some(&b) = word.first()
            && b < 128
        {
            first_byte[usize::from(b >> 6_u8)] |= 1_u64 << (b & 63_u8);
        }
        if let Some(&b) = word.last()
            && b < 128
        {
            last_byte[usize::from(b >> 6_u8)] |= 1_u64 << (b & 63_u8);
        }
        assert!(map.insert(word.to_vec().into_boxed_slice(), id).is_none());
    }
    TextTrie::Hash(Box::new(TextHashData {
        min_len,
        max_len,
        len_mask,
        first_byte,
        last_byte,
        map,
        branch_clauses,
    }))
}

fn empty_program_with_arena(arena: Vec<TrieNode>, gates: Vec<ClauseFastGate>) -> DirectProgram {
    let comp = compiler::factory::new(Off);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let mut program = comp
        .compile_with_capabilities(&[], caps, &[])
        .expect("empty program compiles");
    let body = Arc::make_mut(&mut program.body);
    body.trie_arena = arena.into_boxed_slice();
    body.fast_gates = gates.into_boxed_slice();
    program
}

pub(super) fn active_view<'a>(
    admitted_bits: &'a [BitWord],
    trie_live: &'a [BitWord],
) -> ActiveScreenView<'a> {
    ActiveScreenView {
        admitted: &[],
        admitted_bits,
        active_token_roots: &[],
        active_flat_token_roots: &[],
        active_tok_spans: &[],
        has_exact_tok_spans: Flag::Lowered,
        exclude_hit_spans: &[],
        has_exclude_hit_spans: Flag::Lowered,
        exclude_rule_hits: &[],
        has_exclude_rule_hits: Flag::Lowered,
        kind_flags: &[],
        effective_kind_trie: &[],
        trie_live,
        last_semantic_summary: FileSemanticSummary::Unsupported,
        has_any_active_clauses: Flag::Raised,
    }
}

struct DispatchFixture<'a> {
    program: &'a DirectProgram,
    tree: &'a TinyTree,
    active: ActiveScreenView<'a>,
    ancestors: &'a [AncestorFrame<TinyNode>],
    source: &'a [u8],
}

fn run_with<D>(svc: &D, fixture: &DispatchFixture<'_>, trie_id: TrieId, out: &mut Vec<ClauseId>)
where
    D: DecisionDagServicePort,
{
    let mut scratch = svc.new_scratch();
    svc.reset_file(&mut scratch, Count(8));
    let mut session = D::Session::from((svc, &mut scratch, fixture.tree));
    let mut resumes = Vec::new();
    let mut hits = empty_hits();
    session
        .dispatch(
            fixture.active,
            DecisionDagInput {
                program: fixture.program,
                source: SourceBytes(fixture.source),
                ancestors: fixture.ancestors,
                root: TinyNode(0),
                root_facts: fixture.tree.node(TinyNode(0)),
                nbytes: SourceBytes(fixture.source),
                trie_id,
                active_guards: ScopedGuardMask(0),
            },
            DecisionDagOutput {
                candidates: out,
                resumes: &mut resumes,
                hits: &mut hits,
            },
        )
        .expect("dispatch succeeds");
}

fn check(subject: &impl DecisionDagServicePort) {
    let mut scratch = subject.new_scratch();
    subject.reset_file(&mut scratch, Count(0));
}

#[test]
fn decision_dag_resets_generation_state() {
    let svc = factory::new(Off);
    check(&svc);
}

fn fast_path_test_program() -> (TinyTree, DirectProgram) {
    let facts = NodeFacts {
        kind: KindBits(2),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        },
        tag: OperatorTag::Absent,
    };
    let parent_facts = NodeFacts {
        kind: KindBits(9),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        },
        tag: OperatorTag::Absent,
    };
    let tree = TinyTree {
        nodes: vec![facts, parent_facts],
        field_child: FieldChild::Absent,
        edges: SiblingEdges::Both,
    };
    let trivial = CLAUSE_FAST_GATE_EMPTY;
    let arena = vec![
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate: trivial,
        },
        TrieNode::Leaf(test_plain_leaf(&[1_u16, 2_u16])),
        TrieNode::Split {
            key: SplitKey::Text(test_text_trie_one(b"ping", TrieId(0))),
            wildcard: TRIE_EMPTY,
        },
        TrieNode::Split {
            key: SplitKey::Text(test_text_trie_one(b"ping", TrieId(0))),
            wildcard: TrieId(1),
        },
        TrieNode::Parent {
            steps: 1,
            by_kind: KindLut::One(9, TrieId(0)),
            wildcard: TrieId(1),
        },
        TrieNode::Field {
            field: FieldCode(1),
            by_kind: KindLut::Empty,
            any_kind: TRIE_EMPTY,
            absent: TRIE_EMPTY,
            multi_only: TRIE_EMPTY,
            wildcard: TrieId(0),
            stream_children: Flag::Lowered,
        },
    ];
    let program = empty_program_with_arena(arena, vec![trivial; 4]);
    (tree, program)
}

#[test]
fn root_fast_path_handles_single_leaf_leaf_split_parent_and_dead_root() {
    let (tree, program) = fast_path_test_program();
    let admitted_bits = [BitWord(0b111_u64)];
    let live_all = [BitWord(0b11_1111_u64)];
    let view = active_view(&admitted_bits, &live_all);
    let svc = factory::new(Off);
    let ping = DispatchFixture {
        program: &program,
        tree: &tree,
        active: view,
        ancestors: &[],
        source: b"ping",
    };

    let mut out = vec![ClauseId(7)];
    run_with(&svc, &ping, TRIE_EMPTY, &mut out);
    assert!(out.is_empty(), "dead root clears stale candidates");

    run_with(&svc, &ping, TrieId(0), &mut out);
    assert_eq!(out, vec![ClauseId(0)], "root SingleLeaf emits clause 0");

    run_with(&svc, &ping, TrieId(1), &mut out);
    assert_eq!(
        out,
        vec![ClauseId(1), ClauseId(2)],
        "root Leaf emits clauses 1 and 2"
    );

    run_with(&svc, &ping, TrieId(2), &mut out);
    assert_eq!(out, vec![ClauseId(0)], "single-branch Split matches");

    let miss = DispatchFixture {
        source: b"miss",
        ..ping
    };
    run_with(&svc, &miss, TrieId(2), &mut out);
    assert!(out.is_empty(), "single-branch Split misses cleanly");

    run_with(&svc, &ping, TrieId(3), &mut out);
    assert_eq!(
        out,
        vec![ClauseId(0), ClauseId(1), ClauseId(2)],
        "dual-live Split preserves sub then wildcard order"
    );

    run_with(&svc, &ping, TrieId(4), &mut out);
    assert_eq!(
        out,
        vec![ClauseId(1), ClauseId(2)],
        "root Parent miss runs wildcard"
    );
    let ancestors = [AncestorFrame {
        node: TinyNode(1),
        kind: KindBits(9),
    }];
    let with_parent = DispatchFixture {
        ancestors: &ancestors,
        ..ping
    };
    run_with(&svc, &with_parent, TrieId(4), &mut out);
    assert_eq!(
        out,
        vec![ClauseId(0), ClauseId(1), ClauseId(2)],
        "root Parent hit runs sub then wildcard"
    );

    run_with(&svc, &ping, TrieId(5), &mut out);
    assert_eq!(out, vec![ClauseId(0)], "absent Field falls back cleanly");
}

fn dispatch_err<D>(
    svc: &D,
    fixture: &DispatchFixture<'_>,
    trie_id: TrieId,
    out: &mut Vec<ClauseId>,
) -> Result<(), WalkError>
where
    D: DecisionDagServicePort,
{
    let mut scratch = svc.new_scratch();
    svc.reset_file(&mut scratch, Count(8));
    let mut session = D::Session::from((svc, &mut scratch, fixture.tree));
    let mut resumes = Vec::new();
    let mut hits = empty_hits();
    session.dispatch(
        fixture.active,
        DecisionDagInput {
            program: fixture.program,
            source: SourceBytes(fixture.source),
            ancestors: fixture.ancestors,
            root: TinyNode(0),
            root_facts: fixture.tree.node(TinyNode(0)),
            nbytes: SourceBytes(fixture.source),
            trie_id,
            active_guards: ScopedGuardMask(0),
        },
        DecisionDagOutput {
            candidates: out,
            resumes: &mut resumes,
            hits: &mut hits,
        },
    )
}

#[test]
fn invalid_trie_id_returns_walk_error_library() {
    let (tree, program) = fast_path_test_program();
    let admitted_bits = [BitWord(0b111_u64)];
    let live_all = [BitWord(0b11_1111_u64)];
    let view = active_view(&admitted_bits, &live_all);
    let svc = factory::new(Off);
    let fixture = DispatchFixture {
        program: &program,
        tree: &tree,
        active: view,
        ancestors: &[],
        source: b"ping",
    };
    let mut out = vec![ClauseId(9)];
    let res = dispatch_err(&svc, &fixture, TrieId(999), &mut out);
    assert_eq!(
        res,
        Err(WalkError::Library),
        "out-of-bounds TrieId must fail loudly with WalkError::Library, never Ok(())"
    );
    assert_eq!(out, Vec::new());
}

#[test]
fn reset_to_root_keeps_the_deferred_child_and_restores_the_outer_wildcard() {
    let (mut tree, _) = fast_path_test_program();
    tree.nodes[0].span.end = Offset::from(8_u32);
    tree.nodes[1].span.start = Offset::from(4_u32);
    tree.nodes[1].span.end = Offset::from(8_u32);
    tree.field_child = FieldChild::Single(TinyNode(1));
    let split = |word: &[u8], next| TrieNode::Split {
        key: SplitKey::Text(test_text_trie_one(word, next)),
        wildcard: TRIE_EMPTY,
    };
    let gate = CLAUSE_FAST_GATE_EMPTY;
    let arena = vec![
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate,
        },
        TrieNode::SingleLeaf {
            cid: 1,
            word: 0,
            bit: 2_u64,
            gate,
        },
        TrieNode::SingleLeaf {
            cid: 2,
            word: 0,
            bit: 4_u64,
            gate,
        },
        split(b"pingpong", TrieId(0)),
        TrieNode::ResetToRoot { next: TrieId(3) },
        split(b"pong", TrieId(1)),
        split(b"pingpong", TrieId(2)),
        TrieNode::Field {
            field: FieldCode(1),
            by_kind: KindLut::One(9, TrieId(4)),
            any_kind: TrieId(5),
            absent: TRIE_EMPTY,
            multi_only: TRIE_EMPTY,
            wildcard: TrieId(6),
            stream_children: Flag::Lowered,
        },
    ];
    let program = empty_program_with_arena(arena, vec![gate; 3]);
    let live = [BitWord(u64::MAX)];
    let req = DispatchFixture {
        program: &program,
        tree: &tree,
        active: active_view(&live, &live),
        ancestors: &[],
        source: b"pingpong",
    };
    let mut hits = Vec::new();
    run_with(&factory::new(Off), &req, TrieId(7), &mut hits);
    assert_eq!(hits, vec![ClauseId(0), ClauseId(1), ClauseId(2)]);
}

#[test]
fn r9_p0_4_multi_leaf_runtime_override_and_gate_fail_closed() {
    let (tree, _) = fast_path_test_program();
    let gate = CLAUSE_FAST_GATE_EMPTY;
    let svc = factory::new(Off);
    let admitted = [BitWord(0b111_u64)];
    let live = [BitWord(u64::MAX)];
    let view = active_view(&admitted, &live);

    // 1. Out-of-bounds override range on multi-leaf fails closed with WalkError::Library.
    let bad_override_leaf = TrieNode::Leaf(MultiLeafData {
        clauses: test_clause_set(&[0_u16, 1_u16]),
        overrides_start: 4,
        overrides_len: 1,
    });
    let prog_bad_range = empty_program_with_arena(vec![bad_override_leaf], vec![gate; 2]);
    let fix_bad_range = DispatchFixture {
        program: &prog_bad_range,
        tree: &tree,
        active: view,
        ancestors: &[],
        source: b"ping",
    };
    let mut out = Vec::new();
    assert_eq!(
        dispatch_err(&svc, &fix_bad_range, TrieId(0), &mut out),
        Err(WalkError::Library)
    );

    // 2. Missing fast_gates entry on multi-leaf with overrides fails closed with WalkError::Library.
    let missing_gate_override_leaf = TrieNode::Leaf(MultiLeafData {
        clauses: test_clause_set(&[0_u16, 1_u16]),
        overrides_start: 0,
        overrides_len: 1,
    });
    let prog_missing_gate_ov =
        empty_program_with_arena(vec![missing_gate_override_leaf], vec![gate]);
    let fix_missing_ov = DispatchFixture {
        program: &prog_missing_gate_ov,
        tree: &tree,
        active: view,
        ancestors: &[],
        source: b"ping",
    };
    assert_eq!(
        dispatch_err(&svc, &fix_missing_ov, TrieId(0), &mut out),
        Err(WalkError::Library)
    );

    // 3. Missing fast_gates entry on plain multi-leaf also fails closed with WalkError::Library.
    let plain_missing_gate_leaf = TrieNode::Leaf(test_plain_leaf(&[0_u16, 1_u16]));
    let prog_missing_plain = empty_program_with_arena(vec![plain_missing_gate_leaf], vec![gate]);
    let fix_missing_plain = DispatchFixture {
        program: &prog_missing_plain,
        tree: &tree,
        active: view,
        ancestors: &[],
        source: b"ping",
    };
    assert_eq!(
        dispatch_err(&svc, &fix_missing_plain, TrieId(0), &mut out),
        Err(WalkError::Library)
    );
}
