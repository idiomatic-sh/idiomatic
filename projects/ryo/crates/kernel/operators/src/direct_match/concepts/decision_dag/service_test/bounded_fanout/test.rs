//! Contract tests proving bounded deduplicated fan-out in `TrieNode::ChildKind` and `TrieNode::Field`.

use super::super as parent_test;
use super::super::super::factory;
use super::super::super::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagServicePort,
    DecisionDagSessionServicePort as _, ScopedGuardMask,
};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, CLAUSE_FAST_GATE_EMPTY, ClauseId, SourceBytes, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{KindLut, SplitKey, TrieNode};
use crate::direct_match::schema::DirectProgram;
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
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct CountingNode(usize);

struct CountingWalk;

impl<'a, V: PreorderVisitorServicePort<CountingNode> + 'a> From<(&'a CountingTree, &'a mut V)>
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

struct CountingTree {
    nodes: Vec<(KindBits, FieldCode, ByteSpan, &'static str)>,
    children_of_root: Vec<usize>,
    node_calls: Cell<usize>,
    node_kind_calls: Cell<usize>,
    fact_calls: Cell<usize>,
}

impl CountingTree {
    fn reset_counts(&self) {
        self.node_calls.set(0);
        self.node_kind_calls.set(0);
        self.fact_calls.set(0);
    }
}

impl SyntaxTreeServicePort for CountingTree {
    type Node = CountingNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = CountingWalk
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        CountingNode(0)
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.node_calls.set(self.node_calls.get() + 1);
        let (kind, field, span, _) = self.nodes[node.0];
        NodeFacts {
            kind,
            field,
            span,
            tag: OperatorTag::Absent,
        }
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node_kind_calls.set(self.node_kind_calls.get() + 1);
        self.nodes[node.0].0
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 == 0 && !self.children_of_root.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == 0 {
            out.0
                .extend(self.children_of_root.iter().copied().map(CountingNode));
        }
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        if node.0 == 0 && field == FieldCode(1) && self.children_of_root.len() >= 2 {
            FieldChild::Multiple
        } else {
            FieldChild::Absent
        }
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if node.0 == 0 && field == FieldCode(1) {
            out.0
                .extend(self.children_of_root.iter().copied().map(CountingNode));
        }
    }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.fact_calls.set(self.fact_calls.get() + 1);
        if property == SyntaxProperty::StaticName && !self.nodes[node.0].3.is_empty() {
            Ok(SyntaxValue::Text(self.nodes[node.0].3.into()))
        } else {
            Ok(SyntaxValue::Absent)
        }
    }
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        self.fact_calls.set(self.fact_calls.get() + 1);
        if property == SyntaxProperty::StaticName && !self.nodes[node.0].3.is_empty() {
            Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                self.nodes[node.0].3.as_bytes(),
            )))
        } else {
            Ok(SyntaxFactBytes::Absent)
        }
    }
    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, _: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _: KindBits) -> Flag {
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
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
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

fn build_1000_child_tree() -> (CountingTree, Vec<u8>) {
    // Source holds "other" at 0..5 and "needle" at 5..11; child #777 points to "needle".
    let src = b"otherneedle".to_vec();
    let other_span = ByteSpan {
        start: Offset(0),
        end: Offset(5),
    };
    let needle_span = ByteSpan {
        start: Offset(5),
        end: Offset(11),
    };
    let mut nodes = vec![(KindBits(1), FieldCode(0), other_span, "alpha")];
    let mut children = Vec::with_capacity(1_000);
    for idx in 0_usize..1_000_usize {
        let kind = if idx < 500 {
            KindBits(10)
        } else {
            KindBits(20)
        };
        let span = if idx == 777 { needle_span } else { other_span };
        children.push(nodes.len());
        nodes.push((kind, FieldCode(1), span, ""));
    }
    (
        CountingTree {
            nodes,
            children_of_root: children,
            node_calls: Cell::new(0),
            node_kind_calls: Cell::new(0),
            fact_calls: Cell::new(0),
        },
        src,
    )
}

fn dispatch_with_port<D>(
    svc: &D,
    tree: &CountingTree,
    program: &DirectProgram,
    root_trie: TrieId,
    src: &[u8],
) -> Vec<ClauseId>
where
    D: DecisionDagServicePort,
{
    let admitted = [BitWord(u64::MAX)];
    let live = [BitWord(u64::MAX)];
    let view = parent_test::active_view(&admitted, &live);
    let root_facts = tree.node(CountingNode(0));
    tree.reset_counts();
    let mut scratch = svc.new_scratch();
    svc.reset_file(&mut scratch, Count(8));
    let mut session = D::Session::from((svc, &mut scratch, tree));
    let mut out = Vec::new();
    let mut resumes = Vec::new();
    let mut hits = parent_test::empty_hits();
    session
        .dispatch(
            view,
            DecisionDagInput {
                program,
                source: SourceBytes(src),
                ancestors: &[],
                root: CountingNode(0),
                root_facts,
                nbytes: SourceBytes(src),
                trie_id: root_trie,
                active_guards: ScopedGuardMask(0),
            },
            DecisionDagOutput {
                candidates: &mut out,
                resumes: &mut resumes,
                hits: &mut hits,
            },
        )
        .expect("dispatch succeeds");
    out.sort_unstable();
    out
}

fn dispatch_counting(
    tree: &CountingTree,
    program: &DirectProgram,
    root_trie: TrieId,
    src: &[u8],
) -> Vec<ClauseId> {
    let svc = factory::new(Off);
    dispatch_with_port(&svc, tree, program, root_trie, src)
}

#[test]
fn child_kind_deduplicates_1000_children_to_one_step_per_distinct_kind() {
    let (tree, src) = build_1000_child_tree();
    let trivial = CLAUSE_FAST_GATE_EMPTY;
    let arena = vec![
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate: trivial,
        },
        TrieNode::SingleLeaf {
            cid: 1,
            word: 0,
            bit: 2_u64,
            gate: trivial,
        },
        TrieNode::Split {
            key: SplitKey::StaticName(parent_test::test_text_trie_one(b"alpha", TrieId(0))),
            wildcard: TRIE_EMPTY,
        },
        TrieNode::Split {
            key: SplitKey::StaticName(parent_test::test_text_trie_one(b"alpha", TrieId(1))),
            wildcard: TRIE_EMPTY,
        },
        TrieNode::ChildKind {
            by_kind: KindLut::Two(10_u16, TrieId(2), 20_u16, TrieId(3)),
            wildcard: TRIE_EMPTY,
        },
    ];
    let program = parent_test::empty_program_with_arena(arena, vec![trivial; 4]);
    let out = dispatch_counting(&tree, &program, TrieId(4), &src);
    assert_eq!(out, vec![ClauseId(0), ClauseId(1)]);
    assert_eq!(
        tree.fact_calls.get(),
        2,
        "ChildKind must push each distinct child kind at most once (2 steps, not 1000)"
    );
}

#[test]
fn multi_valued_field_short_circuits_terminal_leaf_branches() {
    let (tree, src) = build_1000_child_tree();
    let trivial = CLAUSE_FAST_GATE_EMPTY;

    // 1. Terminal leaf `by_kind` branches: pushed at most once per distinct kind, zero child `node()` calls.
    let arena_by_kind_leaf = vec![
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate: trivial,
        },
        TrieNode::Leaf(parent_test::test_plain_leaf(&[1_u16, 2_u16])),
        TrieNode::Field {
            field: FieldCode(1),
            by_kind: KindLut::Two(10_u16, TrieId(0), 20_u16, TrieId(1)),
            any_kind: TRIE_EMPTY,
            absent: TRIE_EMPTY,
            multi_only: TRIE_EMPTY,
            wildcard: TRIE_EMPTY,
            stream_children: Flag::Lowered,
        },
    ];
    let prog_leaf = parent_test::empty_program_with_arena(arena_by_kind_leaf, vec![trivial; 4]);
    let out_leaf = dispatch_counting(&tree, &prog_leaf, TrieId(2), &src);
    assert_eq!(out_leaf, vec![ClauseId(0), ClauseId(1), ClauseId(2)]);
    assert_eq!(
        tree.node_calls.get(),
        0,
        "pure terminal leaf by_kind branches must avoid fetching NodeFacts for 1000 children"
    );

    // 2. Terminal leaf `any_kind` branch with empty `by_kind`: pushed once, zero child inspection.
    let arena_any_leaf = vec![
        TrieNode::Leaf(parent_test::test_plain_leaf(&[3_u16, 4_u16])),
        TrieNode::Field {
            field: FieldCode(1),
            by_kind: KindLut::Empty,
            any_kind: TrieId(0),
            absent: TRIE_EMPTY,
            multi_only: TRIE_EMPTY,
            wildcard: TRIE_EMPTY,
            stream_children: Flag::Lowered,
        },
    ];
    let prog_any_leaf = parent_test::empty_program_with_arena(arena_any_leaf, vec![trivial; 6]);
    let out_any_leaf = dispatch_counting(&tree, &prog_any_leaf, TrieId(1), &src);
    assert_eq!(out_any_leaf, vec![ClauseId(3), ClauseId(4)]);
    assert_eq!(tree.node_calls.get(), 0);
    assert_eq!(tree.node_kind_calls.get(), 0);
}

#[test]
fn multi_valued_field_preserves_non_leaf_child_inspection() {
    let (tree, src) = build_1000_child_tree();
    let trivial = CLAUSE_FAST_GATE_EMPTY;

    // 1. Non-leaf `by_kind` branch inspecting child text: MUST still visit child #777 ("needle").
    let arena_non_leaf_by_kind = vec![
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate: trivial,
        },
        TrieNode::Split {
            key: SplitKey::Text(parent_test::test_text_trie_one(b"needle", TrieId(0))),
            wildcard: TRIE_EMPTY,
        },
        TrieNode::Field {
            field: FieldCode(1),
            by_kind: KindLut::One(20_u16, TrieId(1)),
            any_kind: TRIE_EMPTY,
            absent: TRIE_EMPTY,
            multi_only: TRIE_EMPTY,
            wildcard: TRIE_EMPTY,
            stream_children: Flag::Lowered,
        },
    ];
    let prog_non_leaf_by_kind =
        parent_test::empty_program_with_arena(arena_non_leaf_by_kind, vec![trivial; 4]);
    let out_non_leaf_by_kind = dispatch_counting(&tree, &prog_non_leaf_by_kind, TrieId(2), &src);
    assert_eq!(
        out_non_leaf_by_kind,
        vec![ClauseId(0)],
        "non-leaf by_kind branch must still inspect every matching child"
    );

    // 4. Non-leaf `any_kind` branch inspecting child text: MUST still visit child #777 ("needle").
    let arena_non_leaf_any = vec![
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate: trivial,
        },
        TrieNode::Split {
            key: SplitKey::Text(parent_test::test_text_trie_one(b"needle", TrieId(0))),
            wildcard: TRIE_EMPTY,
        },
        TrieNode::Field {
            field: FieldCode(1),
            by_kind: KindLut::Empty,
            any_kind: TrieId(1),
            absent: TRIE_EMPTY,
            multi_only: TRIE_EMPTY,
            wildcard: TRIE_EMPTY,
            stream_children: Flag::Lowered,
        },
    ];
    let prog_non_leaf_any =
        parent_test::empty_program_with_arena(arena_non_leaf_any, vec![trivial; 4]);
    let out_non_leaf_any = dispatch_counting(&tree, &prog_non_leaf_any, TrieId(2), &src);
    assert_eq!(
        out_non_leaf_any,
        vec![ClauseId(0)],
        "non-leaf any_kind branch must still inspect every child"
    );
}

#[test]
fn multi_valued_field_reuses_one_child_register_across_splits() {
    let (tree, src) = build_1000_child_tree();
    let trivial = CLAUSE_FAST_GATE_EMPTY;
    let split = |next| TrieNode::Split {
        key: SplitKey::Text(parent_test::test_text_trie_one(b"needle", next)),
        wildcard: TRIE_EMPTY,
    };
    let arena = vec![
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate: trivial,
        },
        TrieNode::SingleLeaf {
            cid: 1,
            word: 0,
            bit: 2_u64,
            gate: trivial,
        },
        split(TrieId(0)),
        split(TrieId(1)),
        TrieNode::Field {
            field: FieldCode(1),
            by_kind: KindLut::One(20_u16, TrieId(2)),
            any_kind: TrieId(3),
            absent: TRIE_EMPTY,
            multi_only: TRIE_EMPTY,
            wildcard: TRIE_EMPTY,
            stream_children: Flag::Lowered,
        },
    ];
    let program = parent_test::empty_program_with_arena(arena, vec![trivial; 2]);
    let hits = dispatch_counting(&tree, &program, TrieId(4), &src);
    assert_eq!(hits, vec![ClauseId(0), ClauseId(1)]);
    assert_eq!(tree.node_calls.get(), 1_000);
}
