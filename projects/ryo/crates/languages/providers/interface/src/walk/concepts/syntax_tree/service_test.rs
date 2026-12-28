//! Unit tests for shared flat-tree preorder traversal and token-span slicing helpers.

use super::interface::PreorderVisitorServicePort;
use super::schema::{
    KindMask, NodeFacts, NodeInterest, OperatorTag, SyntaxToken, TokenSelection, TokenSignificance,
    WalkDecision,
};
use super::service::{slice_tokens_in_span, walk_flat_preorder};
use crate::connection::errors::WalkError;
use crate::{ByteSpan, FieldCode, Flag, KindBits, Offset};

#[derive(Clone, Copy, Debug)]
struct FlatStub {
    kind: KindBits,
    leaf: Flag,
    subtree_end: usize,
    span: ByteSpan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Event {
    Enter(usize),
    EnterAncestor(usize, KindBits),
    VisitLeaf(usize),
    Leave(usize),
}

struct RecordingVisitor<F, D> {
    interest_of: F,
    decision_of: D,
    events: Vec<Event>,
    fail_on_node: usize,
}

impl<F, D> PreorderVisitorServicePort<usize> for RecordingVisitor<F, D>
where
    F: Fn(KindBits) -> NodeInterest,
    D: Fn(usize) -> WalkDecision,
{
    fn interest(&self, kind: KindBits) -> NodeInterest {
        (self.interest_of)(kind)
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        (self.interest_of)(kind)
    }

    fn enter(&mut self, node: usize, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        if node == self.fail_on_node {
            return Err(WalkError::Rejected);
        }
        assert_eq!(facts.field, FieldCode::NO_FIELD);
        self.events.push(Event::Enter(node));
        Ok((self.decision_of)(node))
    }

    fn enter_ancestor(&mut self, node: usize, kind: KindBits) -> Result<WalkDecision, WalkError> {
        if node == self.fail_on_node {
            return Err(WalkError::Rejected);
        }
        self.events.push(Event::EnterAncestor(node, kind));
        Ok((self.decision_of)(node))
    }

    fn leave(&mut self, node: usize) {
        self.events.push(Event::Leave(node));
    }

    fn visit_leaf(&mut self, node: usize, _facts: NodeFacts) -> Result<(), WalkError> {
        if node == self.fail_on_node {
            return Err(WalkError::Rejected);
        }
        self.events.push(Event::VisitLeaf(node));
        Ok(())
    }
}

fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

fn stub_facts(flat: FlatStub) -> NodeFacts {
    NodeFacts {
        kind: flat.kind,
        field: FieldCode::NO_FIELD,
        tag: OperatorTag::Absent,
        span: flat.span,
    }
}

fn sample_tree() -> [FlatStub; 6] {
    // Tree layout (preorder):
    // 0: Root (kind 1, non-leaf, end 6)
    //   1: Block (kind 2, non-leaf, end 4)
    //     2: LeafA (kind 3, leaf, end 3)
    //     3: LeafB (kind 4, leaf, end 4)
    //   4: EmptyContainer (kind 2, non-leaf, end 5)
    //   5: LeafC (kind 3, leaf, end 6)
    [
        FlatStub {
            kind: KindBits(1),
            leaf: Flag::Lowered,
            subtree_end: 6,
            span: span(0, 30),
        },
        FlatStub {
            kind: KindBits(2),
            leaf: Flag::Lowered,
            subtree_end: 4,
            span: span(0, 15),
        },
        FlatStub {
            kind: KindBits(3),
            leaf: Flag::Raised,
            subtree_end: 3,
            span: span(1, 5),
        },
        FlatStub {
            kind: KindBits(4),
            leaf: Flag::Raised,
            subtree_end: 4,
            span: span(6, 10),
        },
        FlatStub {
            kind: KindBits(2),
            leaf: Flag::Lowered,
            subtree_end: 5,
            span: span(16, 20),
        },
        FlatStub {
            kind: KindBits(3),
            leaf: Flag::Raised,
            subtree_end: 6,
            span: span(21, 28),
        },
    ]
}

fn run_walk<F, D>(nodes: &[FlatStub], visitor: &mut RecordingVisitor<F, D>) -> Result<(), WalkError>
where
    F: Fn(KindBits) -> NodeInterest,
    D: Fn(usize) -> WalkDecision,
{
    walk_flat_preorder(
        nodes.len(),
        |idx| nodes[idx].kind,
        |idx| nodes[idx].leaf,
        |idx| nodes[idx].subtree_end,
        Ok,
        |idx, _| stub_facts(nodes[idx]),
        visitor,
    )
}

#[test]
fn walk_flat_preorder_emits_balanced_enter_visit_leaf_and_leave() {
    let nodes = sample_tree();
    let mut visitor = RecordingVisitor {
        interest_of: |_| NodeInterest::Visit,
        decision_of: |_| WalkDecision::Descend,
        events: Vec::new(),
        fail_on_node: usize::MAX,
    };
    let res = run_walk(&nodes, &mut visitor);
    assert_eq!(res, Ok(()));
    assert_eq!(
        visitor.events,
        vec![
            Event::Enter(0),
            Event::Enter(1),
            Event::VisitLeaf(2),
            Event::VisitLeaf(3),
            Event::Leave(1),
            Event::Enter(4),
            Event::Leave(4),
            Event::VisitLeaf(5),
            Event::Leave(0),
        ]
    );
}

#[test]
fn walk_flat_preorder_honors_interest_variants_and_skip_decision() {
    let nodes = sample_tree();
    // Root = DescendOnly, Block = AncestorsOnly, LeafA = Visit, LeafB = SkipSubtree.
    let mut visitor = RecordingVisitor {
        interest_of: |kind| match u16::from(kind) {
            1 => NodeInterest::DescendOnly,
            2 => NodeInterest::AncestorsOnly,
            3 => NodeInterest::Visit,
            _ => NodeInterest::SkipSubtree,
        },
        decision_of: |_| WalkDecision::Descend,
        events: Vec::new(),
        fail_on_node: usize::MAX,
    };
    assert_eq!(run_walk(&nodes, &mut visitor), Ok(()));
    assert_eq!(
        visitor.events,
        vec![
            Event::EnterAncestor(1, KindBits(2)),
            Event::VisitLeaf(2),
            Event::Leave(1),
            Event::EnterAncestor(4, KindBits(2)),
            Event::Leave(4),
            Event::VisitLeaf(5),
        ]
    );

    // AncestorsOnly on a leaf skips it completely without calling enter_ancestor or leave.
    let mut leaf_anc_visitor = RecordingVisitor {
        interest_of: |kind| match u16::from(kind) {
            3 => NodeInterest::AncestorsOnly,
            _ => NodeInterest::DescendOnly,
        },
        decision_of: |_| WalkDecision::Descend,
        events: Vec::new(),
        fail_on_node: usize::MAX,
    };
    assert_eq!(run_walk(&nodes, &mut leaf_anc_visitor), Ok(()));
    assert_eq!(leaf_anc_visitor.events, Vec::new());

    // WalkDecision::SkipSubtree skips descendants and emits no leave for the skipped node.
    let mut skip_visitor = RecordingVisitor {
        interest_of: |_| NodeInterest::Visit,
        decision_of: |node| {
            if node == 1 {
                WalkDecision::SkipSubtree
            } else {
                WalkDecision::Descend
            }
        },
        events: Vec::new(),
        fail_on_node: usize::MAX,
    };
    assert_eq!(run_walk(&nodes, &mut skip_visitor), Ok(()));
    assert_eq!(
        skip_visitor.events,
        vec![
            Event::Enter(0),
            Event::Enter(1),
            Event::Enter(4),
            Event::Leave(4),
            Event::VisitLeaf(5),
            Event::Leave(0),
        ]
    );
}

#[test]
fn walk_flat_preorder_handles_empty_deep_chains_and_errors() {
    let mut empty_visitor = RecordingVisitor {
        interest_of: |_| NodeInterest::Visit,
        decision_of: |_| WalkDecision::Descend,
        events: Vec::new(),
        fail_on_node: usize::MAX,
    };
    assert_eq!(run_walk(&[], &mut empty_visitor), Ok(()));
    assert_eq!(empty_visitor.events, Vec::new());

    // Deep nested chain (1,000 levels) executes iteratively without stack overflow.
    let depth = 1_000_usize;
    let mut chain = Vec::with_capacity(depth);
    for idx in 0..depth {
        chain.push(FlatStub {
            kind: KindBits(1),
            leaf: if idx + 1 == depth {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            subtree_end: depth,
            span: span(0, 1),
        });
    }
    let mut deep_visitor = RecordingVisitor {
        interest_of: |_| NodeInterest::Visit,
        decision_of: |_| WalkDecision::Descend,
        events: Vec::new(),
        fail_on_node: usize::MAX,
    };
    assert_eq!(run_walk(&chain, &mut deep_visitor), Ok(()));
    assert_eq!(deep_visitor.events.len(), (depth - 1) * 2 + 1);
    assert_eq!(deep_visitor.events.first(), Some(&Event::Enter(0)));
    assert_eq!(
        deep_visitor.events.get(depth - 1),
        Some(&Event::VisitLeaf(depth - 1))
    );
    assert_eq!(deep_visitor.events.last(), Some(&Event::Leave(0)));

    // Propagates errors from node_handle and visitor callbacks immediately.
    let nodes = sample_tree();
    let mut err_visitor = RecordingVisitor {
        interest_of: |_| NodeInterest::Visit,
        decision_of: |_| WalkDecision::Descend,
        events: Vec::new(),
        fail_on_node: 2,
    };
    assert_eq!(run_walk(&nodes, &mut err_visitor), Err(WalkError::Rejected));

    let handle_err = walk_flat_preorder(
        nodes.len(),
        |idx| nodes[idx].kind,
        |idx| nodes[idx].leaf,
        |idx| nodes[idx].subtree_end,
        |idx| {
            if idx == 1 {
                Err(WalkError::Rejected)
            } else {
                Ok(idx)
            }
        },
        |idx, _| stub_facts(nodes[idx]),
        &mut RecordingVisitor {
            interest_of: |_| NodeInterest::Visit,
            decision_of: |_| WalkDecision::Descend,
            events: Vec::new(),
            fail_on_node: usize::MAX,
        },
    );
    assert_eq!(handle_err, Err(WalkError::Rejected));
}

#[test]
fn slice_tokens_in_span_filters_by_bounds_and_selection() {
    let tok = |kind: u16, start: u32, end: u32, significance: TokenSignificance| SyntaxToken {
        kind: KindBits(kind),
        field: FieldCode::NO_FIELD,
        span: span(start, end),
        significance,
    };
    let tokens = [
        tok(1, 0, 4, TokenSignificance::Significant),
        tok(2, 4, 8, TokenSignificance::Trivia),
        tok(3, 8, 12, TokenSignificance::Significant),
        tok(2, 12, 14, TokenSignificance::Trivia),
        tok(4, 14, 20, TokenSignificance::Significant),
        tok(5, 20, 24, TokenSignificance::Significant),
    ];

    // Exact boundaries, excluding straddling tokens at start (4..8 starts before 5) and end (14..20 ends after 18).
    let mut out = Vec::new();
    slice_tokens_in_span(&tokens, span(5, 18), TokenSelection::All, &mut out);
    assert_eq!(out, vec![tokens[2], tokens[3]]);

    // SignificantOnly omits trivia within [4, 20).
    out.clear();
    slice_tokens_in_span(
        &tokens,
        span(4, 20),
        TokenSelection::SignificantOnly,
        &mut out,
    );
    assert_eq!(out, vec![tokens[2], tokens[4]]);

    // Only(mask) selects matching kinds regardless of significance.
    let mut mask = KindMask::EMPTY;
    mask.extend([KindBits(2), KindBits(5)]);
    out.clear();
    slice_tokens_in_span(&tokens, span(0, 24), TokenSelection::Only(mask), &mut out);
    assert_eq!(out, vec![tokens[1], tokens[3], tokens[5]]);

    // Empty and inverted spans append nothing.
    out.clear();
    slice_tokens_in_span(&tokens, span(10, 10), TokenSelection::All, &mut out);
    slice_tokens_in_span(&tokens, span(15, 10), TokenSelection::All, &mut out);
    slice_tokens_in_span(&[], span(0, 10), TokenSelection::All, &mut out);
    assert_eq!(out, Vec::new());
}
