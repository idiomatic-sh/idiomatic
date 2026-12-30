//! Dead-branch pruning tests for `DecisionDagService` (`FactZero`, `HasSemanticEdge`, `BindingTarget`).

use super::super as parent_test;
use super::super::super::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagScratch, DecisionDagServicePort,
    DecisionDagSessionServicePort as _, ScopedGuardMask,
};
use super::super::super::service::DecisionDagService;
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, CLAUSE_FAST_GATE_EMPTY, ClauseId, SourceBytes, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{SplitKey, TextTrie, TrieNode};
use instrumentation::Off;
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
use std::cell::Cell;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct CountingNode(usize);

struct CountingTree {
    fact: NodeFacts,
    fact_calls: Cell<usize>,
    sem_edge_calls: Cell<usize>,
}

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

impl SyntaxTreeServicePort for CountingTree {
    type Node = CountingNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = CountingWalk
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        CountingNode(0)
    }
    fn node(&self, _node: Self::Node) -> NodeFacts {
        self.fact
    }
    fn node_kind(&self, _node: Self::Node) -> KindBits {
        self.fact.kind
    }
    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Raised
    }
    fn children(&self, _node: Self::Node, _out: &mut NodeList<Self::Node>) {}
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }
    fn field_children(
        &self,
        _node: Self::Node,
        _field: FieldCode,
        _out: &mut NodeList<Self::Node>,
    ) {
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.fact_calls.set(self.fact_calls.get() + 1);
        Ok(SyntaxValue::Number(0_i64.into()))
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
        self.sem_edge_calls.set(self.sem_edge_calls.get() + 1);
        Flag::Raised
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
        _node: Self::Node,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Ok(SyntaxFactBytes::Absent)
    }
}

#[test]
fn dead_fact_zero_and_has_semantic_edge_splits_never_query_tree() {
    let (_, mut program) = parent_test::fast_path_test_program();
    let gate = CLAUSE_FAST_GATE_EMPTY;
    Arc::make_mut(&mut program.body).trie_arena = Box::new([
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
        fact_calls: Cell::new(0),
        sem_edge_calls: Cell::new(0),
    };
    let svc = DecisionDagService::new(Off);
    let mut scratch = svc.new_scratch();
    let mut out = Vec::new();

    let admitted_clause1 = [BitWord(0b10_u64)];
    let live_without_zero = [BitWord(0b1110_u64)];
    let dead_view = parent_test::active_view(&admitted_clause1, &live_without_zero);

    let run = |disp: &DecisionDagService<Off>,
               sc: &mut DecisionDagScratch,
               view,
               trie_id,
               hits_out: &mut Vec<ClauseId>| {
        disp.reset_file(sc, Count(4));
        let mut session =
            <DecisionDagService<Off> as DecisionDagServicePort>::Session::from((disp, sc, &tree));
        let (mut resumes, mut hits) = (Vec::new(), parent_test::empty_hits());
        let input = DecisionDagInput {
            program: &program,
            source: SourceBytes(b"ping"),
            ancestors: &[],
            root: CountingNode(0),
            root_facts: tree.fact,
            nbytes: SourceBytes(b"ping"),
            trie_id,
            active_guards: ScopedGuardMask(0),
        };
        let out_sinks = DecisionDagOutput {
            candidates: hits_out,
            resumes: &mut resumes,
            hits: &mut hits,
        };
        session.dispatch(view, input, out_sinks).expect("dispatch");
    };

    run(&svc, &mut scratch, dead_view, TrieId(2), &mut out);
    assert_eq!(out, vec![ClauseId(1)]);
    assert_eq!(
        tree.fact_calls.get(),
        0,
        "R2.17: dead FactZero(FlowReachable) branch must NEVER call tree.fact()"
    );

    run(&svc, &mut scratch, dead_view, TrieId(3), &mut out);
    assert_eq!(out, vec![ClauseId(1)]);
    assert_eq!(
        tree.sem_edge_calls.get(),
        0,
        "R2.17: dead HasSemanticEdge branch must NEVER call tree.has_semantic_edge()"
    );

    let admitted_both = [BitWord(0b11_u64)];
    let live_all = [BitWord(0b1111_u64)];
    let live_view = parent_test::active_view(&admitted_both, &live_all);
    run(&svc, &mut scratch, live_view, TrieId(2), &mut out);
    assert_eq!(out, vec![ClauseId(0), ClauseId(1)]);
    assert_eq!(tree.fact_calls.get(), 1);

    run(&svc, &mut scratch, live_view, TrieId(3), &mut out);
    assert_eq!(out, vec![ClauseId(0), ClauseId(1)]);
    assert_eq!(tree.sem_edge_calls.get(), 1);
}

#[test]
fn dead_binding_target_hash_split_skips_fact_query() {
    let (_, mut program) = parent_test::fast_path_test_program();
    let gate = CLAUSE_FAST_GATE_EMPTY;
    let hash_trie = parent_test::test_text_trie_hash(
        &[
            (b"alpha", TrieId(0)),
            (b"bravo", TrieId(0)),
            (b"charl", TrieId(0)),
            (b"delta", TrieId(0)),
        ],
        parent_test::test_clause_set(&[0_u16]),
    );
    assert!(matches!(hash_trie, TextTrie::Hash(_)));
    Arc::make_mut(&mut program.body).trie_arena = Box::new([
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
        fact_calls: Cell::new(0),
        sem_edge_calls: Cell::new(0),
    };
    let svc = DecisionDagService::new(Off);
    let mut scratch = svc.new_scratch();
    let mut out = Vec::new();
    let admitted_wild_only = [BitWord(0b10_u64)];
    let live_wild_only = [BitWord(0b110_u64)];
    let dead_view = parent_test::active_view(&admitted_wild_only, &live_wild_only);

    svc.reset_file(&mut scratch, Count(2));
    let mut session = <DecisionDagService<Off> as DecisionDagServicePort>::Session::from((
        &svc,
        &mut scratch,
        &tree,
    ));
    let mut resumes = Vec::new();
    let mut hits = parent_test::empty_hits();
    session
        .dispatch(
            dead_view,
            DecisionDagInput {
                program: &program,
                source: SourceBytes(b"alpha"),
                ancestors: &[],
                root: CountingNode(0),
                root_facts: tree.fact,
                nbytes: SourceBytes(b"alpha"),
                trie_id: TrieId(2),
                active_guards: ScopedGuardMask(0),
            },
            DecisionDagOutput {
                candidates: &mut out,
                resumes: &mut resumes,
                hits: &mut hits,
            },
        )
        .expect("dispatch succeeds");
    assert_eq!(out, vec![ClauseId(1)]);
    assert_eq!(
        tree.fact_calls.get(),
        0,
        "dead TextTrie::Hash BindingTarget split must skip tree.fact(BindingTarget) via branch_clauses"
    );
}
