//! Unit proofs for `TrieDispatchService`.

mod bounded_fanout;
mod multi_branch;

use super::factory;
use super::interface::{
    TrieDispatchInput, TrieDispatchServicePort, TrieDispatchSessionServicePort as _,
};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{
    ClauseSet, KindLut, SplitKey, TextTrie, TrieNode,
};
use crate::direct_match::schema::{BitWord, ClauseId, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup, NodeOperator, OperatorTag,
    SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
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

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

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
        MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
        SyntaxPropertyMask,
    };
    let comp = compiler::factory::new(Off);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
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
        trie_live,
    }
}

struct DispatchFixture<'a> {
    program: &'a DirectProgram,
    tree: &'a TinyTree,
    active: ActiveScreenView<'a>,
    ancestors: &'a [AncestorFrame<usize>],
    source: &'a [u8],
}

fn run_with<D>(svc: &mut D, fixture: &DispatchFixture<'_>, trie_id: TrieId, out: &mut Vec<ClauseId>)
where
    D: TrieDispatchServicePort,
{
    svc.reset_file(Count(8));
    let mut session = D::Session::from((svc, fixture.tree));
    session
        .dispatch(
            fixture.active,
            TrieDispatchInput {
                program: fixture.program,
                source: SourceBytes(fixture.source),
                ancestors: fixture.ancestors,
                root: 0,
                root_facts: fixture.tree.node(0),
                nbytes: SourceBytes(fixture.source),
                trie_id,
            },
            out,
        )
        .expect("dispatch succeeds");
}

fn check(mut subject: impl TrieDispatchServicePort) {
    subject.reset_file(Count(0));
}

#[test]
fn trie_dispatch_resets_generation_state() {
    check(factory::new(Off));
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
        TrieNode::Leaf(ClauseSet::from(vec![1_u16, 2_u16])),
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
    let mut svc = factory::new(Off);
    let ping = DispatchFixture {
        program: &program,
        tree: &tree,
        active: view,
        ancestors: &[],
        source: b"ping",
    };

    let mut out = vec![ClauseId(7)];
    run_with(&mut svc, &ping, TRIE_EMPTY, &mut out);
    assert!(out.is_empty(), "dead root clears stale candidates");

    run_with(&mut svc, &ping, TrieId(0), &mut out);
    assert_eq!(out, vec![ClauseId(0)], "root SingleLeaf emits clause 0");

    run_with(&mut svc, &ping, TrieId(1), &mut out);
    assert_eq!(
        out,
        vec![ClauseId(1), ClauseId(2)],
        "root Leaf emits clauses 1 and 2"
    );

    run_with(&mut svc, &ping, TrieId(2), &mut out);
    assert_eq!(out, vec![ClauseId(0)], "single-branch Split matches");

    let miss = DispatchFixture {
        source: b"miss",
        ..ping
    };
    run_with(&mut svc, &miss, TrieId(2), &mut out);
    assert!(out.is_empty(), "single-branch Split misses cleanly");

    run_with(&mut svc, &ping, TrieId(3), &mut out);
    assert_eq!(
        out,
        vec![ClauseId(0), ClauseId(1), ClauseId(2)],
        "dual-live Split preserves sub then wildcard order"
    );

    run_with(&mut svc, &ping, TrieId(4), &mut out);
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
    run_with(&mut svc, &with_parent, TrieId(4), &mut out);
    assert_eq!(
        out,
        vec![ClauseId(0), ClauseId(1), ClauseId(2)],
        "root Parent hit runs sub then wildcard"
    );

    run_with(&mut svc, &ping, TrieId(5), &mut out);
    assert_eq!(out, vec![ClauseId(0)], "absent Field falls back cleanly");
}

fn dispatch_err<D>(
    svc: &mut D,
    fixture: &DispatchFixture<'_>,
    trie_id: TrieId,
    out: &mut Vec<ClauseId>,
) -> Result<(), WalkError>
where
    D: TrieDispatchServicePort,
{
    svc.reset_file(Count(8));
    let mut session = D::Session::from((svc, fixture.tree));
    session.dispatch(
        fixture.active,
        TrieDispatchInput {
            program: fixture.program,
            source: SourceBytes(fixture.source),
            ancestors: fixture.ancestors,
            root: 0,
            root_facts: fixture.tree.node(0),
            nbytes: SourceBytes(fixture.source),
            trie_id,
        },
        out,
    )
}

#[test]
fn invalid_trie_id_returns_walk_error_library() {
    let (tree, program) = fast_path_test_program();
    let admitted_bits = [BitWord(0b111_u64)];
    let live_all = [BitWord(0b11_1111_u64)];
    let view = active_view(&admitted_bits, &live_all);
    let mut svc = factory::new(Off);
    let fixture = DispatchFixture {
        program: &program,
        tree: &tree,
        active: view,
        ancestors: &[],
        source: b"ping",
    };
    let mut out = vec![ClauseId(9)];
    let res = dispatch_err(&mut svc, &fixture, TrieId(999), &mut out);
    assert_eq!(
        res,
        Err(WalkError::Library),
        "out-of-bounds TrieId must fail loudly with WalkError::Library, never Ok(())"
    );
    assert_eq!(out, Vec::new());
}

struct CountingTree {
    fact: NodeFacts,
    fact_calls: std::cell::Cell<usize>,
    sem_edge_calls: std::cell::Cell<usize>,
}

struct CountingWalk;
impl<'a, V: PreorderVisitorServicePort<usize> + 'a> From<(&'a CountingTree, &'a mut V)>
    for CountingWalk
{
    fn from((_tree, _visitor): (&'a CountingTree, &'a mut V)) -> Self {
        Self
    }
}
impl PreorderWalkServicePort for CountingWalk {
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl SyntaxTreeServicePort for CountingTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = CountingWalk
    where
        Self: 'a;

    fn root(&self) -> usize {
        0
    }
    fn node(&self, _node: usize) -> NodeFacts {
        self.fact
    }
    fn node_kind(&self, _node: usize) -> KindBits {
        self.fact.kind
    }
    fn is_leaf(&self, _node: usize) -> Flag {
        Flag::Raised
    }
    fn children(&self, _node: usize, _out: &mut Vec<usize>) {}
    fn field_child(&self, _node: usize, _field: FieldCode) -> FieldChild<usize> {
        FieldChild::Absent
    }
    fn field_children(&self, _node: usize, _field: FieldCode, _out: &mut Vec<usize>) {}
    fn sibling_edges(&self, _node: usize) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _node: usize) -> NodeOperator {
        NodeOperator::Absent
    }
    fn tokens(&self, _node: usize, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn fact(&self, _node: usize, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.fact_calls.set(self.fact_calls.get() + 1);
        Ok(SyntaxValue::Number(0_i64.into()))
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
        self.sem_edge_calls.set(self.sem_edge_calls.get() + 1);
        Flag::Raised
    }
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
    fn flow_region(&self, _entry: usize) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn with_fact_bytes<R>(
        &self,
        _node: usize,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Ok(FactBytesMatch::Absent)
    }
}

#[test]
fn dead_fact_zero_and_has_semantic_edge_splits_never_query_tree() {
    let (_, mut program) = fast_path_test_program();
    let gate = ClauseFastGate::empty();
    program.body.trie_arena = Box::new([
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate,
        },
        TrieNode::SingleLeaf {
            cid: 1,
            word: 0,
            bit: 1_u64 << 1_u32,
            gate,
        },
        TrieNode::Split {
            key: SplitKey::FactZero {
                property: SyntaxProperty::FlowReachable,
                next: TrieId(0),
            },
            wildcard: TrieId(1),
        },
        TrieNode::Split {
            key: SplitKey::HasSemanticEdge {
                edge: SemanticEdge::Declaration,
                next: TrieId(0),
            },
            wildcard: TrieId(1),
        },
    ]);

    let tree = CountingTree {
        fact: NodeFacts {
            kind: KindBits(1),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
            },
            tag: OperatorTag::Absent,
        },
        fact_calls: std::cell::Cell::new(0),
        sem_edge_calls: std::cell::Cell::new(0),
    };
    let mut svc = super::service::TrieDispatchService::new(Off);
    let mut out = Vec::new();

    // Node 0 (constrained child) is DEAD in trie_live; nodes 1, 2, 3 are LIVE.
    let admitted_clause1 = [BitWord(0b10_u64)];
    let live_without_zero = [BitWord(0b1110_u64)];
    let dead_view = active_view(&admitted_clause1, &live_without_zero);

    let run = |disp: &mut super::service::TrieDispatchService<Off>,
               view,
               trie_id,
               hits_out: &mut Vec<ClauseId>| {
        disp.reset_file(Count(4));
        let mut session =
            <super::service::TrieDispatchService<Off> as TrieDispatchServicePort>::Session::from((
                disp, &tree,
            ));
        session
            .dispatch(
                view,
                TrieDispatchInput {
                    program: &program,
                    source: SourceBytes(b"ping"),
                    ancestors: &[],
                    root: 0,
                    root_facts: tree.fact,
                    nbytes: SourceBytes(b"ping"),
                    trie_id,
                },
                hits_out,
            )
            .expect("dispatch succeeds");
    };

    run(&mut svc, dead_view, TrieId(2), &mut out);
    assert_eq!(out, vec![ClauseId(1)]);
    assert_eq!(
        tree.fact_calls.get(),
        0,
        "R2.17: dead FactZero(FlowReachable) branch must NEVER call tree.fact()"
    );

    run(&mut svc, dead_view, TrieId(3), &mut out);
    assert_eq!(out, vec![ClauseId(1)]);
    assert_eq!(
        tree.sem_edge_calls.get(),
        0,
        "R2.17: dead HasSemanticEdge branch must NEVER call tree.has_semantic_edge()"
    );

    // Control: when node 0 IS live, both queries execute and emit both clauses.
    let admitted_both = [BitWord(0b11_u64)];
    let live_all = [BitWord(0b1111_u64)];
    let live_view = active_view(&admitted_both, &live_all);
    run(&mut svc, live_view, TrieId(2), &mut out);
    assert_eq!(out, vec![ClauseId(0), ClauseId(1)]);
    assert_eq!(tree.fact_calls.get(), 1);

    run(&mut svc, live_view, TrieId(3), &mut out);
    assert_eq!(out, vec![ClauseId(0), ClauseId(1)]);
    assert_eq!(tree.sem_edge_calls.get(), 1);
}

#[test]
fn dead_binding_target_hash_split_skips_fact_query() {
    let (_, mut program) = fast_path_test_program();
    let gate = ClauseFastGate::empty();
    let hash_entries: Vec<(Box<[u8]>, TrieId)> = [b"alpha", b"bravo", b"charl", b"delta"]
        .into_iter()
        .map(|word| (Box::<[u8]>::from(word.as_slice()), TrieId(0)))
        .collect();
    let hash_trie = TextTrie::from_entries(hash_entries, ClauseSet::from(vec![0_u16]));
    assert!(matches!(hash_trie, TextTrie::Hash(_)));
    program.body.trie_arena = Box::new([
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate,
        },
        TrieNode::SingleLeaf {
            cid: 1,
            word: 0,
            bit: 1_u64 << 1_u32,
            gate,
        },
        TrieNode::Split {
            key: SplitKey::BindingTarget(hash_trie),
            wildcard: TrieId(1),
        },
    ]);

    let tree = CountingTree {
        fact: NodeFacts {
            kind: KindBits(1),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(5_u32),
            },
            tag: OperatorTag::Absent,
        },
        fact_calls: std::cell::Cell::new(0),
        sem_edge_calls: std::cell::Cell::new(0),
    };
    let mut svc = super::service::TrieDispatchService::new(Off);
    let mut out = Vec::new();
    let admitted_wild_only = [BitWord(0b10_u64)];
    let live_wild_only = [BitWord(0b110_u64)];
    let dead_view = active_view(&admitted_wild_only, &live_wild_only);

    svc.reset_file(Count(2));
    let mut session =
        <super::service::TrieDispatchService<Off> as TrieDispatchServicePort>::Session::from((
            &mut svc, &tree,
        ));
    session
        .dispatch(
            dead_view,
            TrieDispatchInput {
                program: &program,
                source: SourceBytes(b"alpha"),
                ancestors: &[],
                root: 0,
                root_facts: tree.fact,
                nbytes: SourceBytes(b"alpha"),
                trie_id: TrieId(2),
            },
            &mut out,
        )
        .expect("dispatch succeeds");
    assert_eq!(out, vec![ClauseId(1)]);
    assert_eq!(
        tree.fact_calls.get(),
        0,
        "dead TextTrie::Hash BindingTarget split must skip tree.fact(BindingTarget) via branch_clauses"
    );
}
