//! Unit proofs for `DecisionDagService`.

mod bounded_fanout;
mod dead_branch_pruning;
mod multi_branch;

use super::factory;
use super::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagServicePort, DecisionDagSessionServicePort as _,
};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{
    ClauseSet, KindLut, MultiLeafData, SplitKey, TextTrie, TrieNode,
};
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::{BitWord, ClauseId, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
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

struct TinyWalk;

impl<'a, V: PreorderVisitorServicePort<usize> + 'a> From<(&'a TinyTree, &'a mut V)> for TinyWalk {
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
    field_child: FieldChild<usize>,
    edges: SiblingEdges,
}

impl SyntaxTreeServicePort for TinyTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TinyWalk
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.nodes.get(node).copied().unwrap_or(NodeFacts {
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

    fn children(&self, _node: Self::Node, _out: &mut Vec<Self::Node>) {}

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        self.field_child
    }

    fn field_children(&self, _node: Self::Node, _field: FieldCode, _out: &mut Vec<Self::Node>) {}

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        self.edges
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}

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

    fn with_fact_bytes<R>(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Ok(FactBytesMatch::Absent)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<Self::Node>) {}

    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        ryo_language::walk::concepts::syntax_tree::service::collect_span_tokens(
            self, node, selection, out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        ryo_language::walk::concepts::syntax_tree::service::collect_file_tokens(
            self, selection, out,
        );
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

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

fn empty_program_with_arena(arena: Vec<TrieNode>, gates: Vec<ClauseFastGate>) -> DirectProgram {
    use ryo_relations::description::types::{
        BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
        MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
        SyntaxPropertyMask,
    };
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
    program.body.trie_arena = arena.into_boxed_slice();
    program.body.fast_gates = gates.into_boxed_slice();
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
    ancestors: &'a [AncestorFrame<usize>],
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
    let mut hits = HitSlab::new();
    session
        .dispatch(
            fixture.active,
            DecisionDagInput {
                program: fixture.program,
                source: SourceBytes(fixture.source),
                ancestors: fixture.ancestors,
                root: 0,
                root_facts: fixture.tree.node(0),
                nbytes: SourceBytes(fixture.source),
                trie_id,
                active_guards: 0,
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
    let trivial = ClauseFastGate::empty();
    let arena = vec![
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate: trivial,
        },
        TrieNode::Leaf(MultiLeafData::plain(ClauseSet::from(vec![1_u16, 2_u16]))),
        TrieNode::Split {
            key: SplitKey::Text(TextTrie::from(vec![(
                b"ping".to_vec().into_boxed_slice(),
                TrieId(0),
            )])),
            wildcard: TRIE_EMPTY,
        },
        TrieNode::Split {
            key: SplitKey::Text(TextTrie::from(vec![(
                b"ping".to_vec().into_boxed_slice(),
                TrieId(0),
            )])),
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
        node: 1,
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
    let mut hits = HitSlab::new();
    session.dispatch(
        fixture.active,
        DecisionDagInput {
            program: fixture.program,
            source: SourceBytes(fixture.source),
            ancestors: fixture.ancestors,
            root: 0,
            root_facts: fixture.tree.node(0),
            nbytes: SourceBytes(fixture.source),
            trie_id,
            active_guards: 0,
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
    tree.field_child = FieldChild::Single(1);
    let split = |word: &[u8], next| TrieNode::Split {
        key: SplitKey::Text(TextTrie::from(vec![(
            word.to_vec().into_boxed_slice(),
            next,
        )])),
        wildcard: TRIE_EMPTY,
    };
    let gate = ClauseFastGate::empty();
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
