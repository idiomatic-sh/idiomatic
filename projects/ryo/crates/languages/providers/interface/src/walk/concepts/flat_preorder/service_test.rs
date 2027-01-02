//! Contract tests for `FlatPreorderServicePort`.

use super::factory;
use super::interface::{FlatPreorderServicePort, SliceTreeServicePort};
use super::types::{PreorderNodeCount, PreorderNodeEntry, PreorderNodeIndex, PreorderSubtreeEnd};
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort;
use crate::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, OperatorTag, WalkDecision,
};
use crate::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use instrumentation::Off;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TestNode(usize);

struct TestFlatTree {
    entries: Vec<PreorderNodeEntry>,
}

impl SliceTreeServicePort for TestFlatTree {
    type Node = TestNode;

    fn node_count(&self) -> PreorderNodeCount {
        PreorderNodeCount(self.entries.len())
    }

    fn flat_entry(&self, index: PreorderNodeIndex) -> PreorderNodeEntry {
        self.entries[index.0]
    }

    fn make_node(&self, index: PreorderNodeIndex) -> Result<Self::Node, WalkError> {
        Ok(TestNode(index.0))
    }

    fn flat_node_facts(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: self.entries[node.0].kind,
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(1_u32),
            },
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Enter(usize),
    EnterAncestor(usize, u16),
    Leaf(usize),
    Leave(usize),
}

struct RecordingVisitor {
    events: Vec<Event>,
}

impl PreorderVisitorServicePort<TestNode> for RecordingVisitor {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        match u16::from(kind) {
            1 => NodeInterest::AncestorsOnly,
            2 => NodeInterest::DescendOnly,
            3 => NodeInterest::SkipSubtree,
            _ => NodeInterest::Visit,
        }
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        match u16::from(kind) {
            5 => NodeInterest::Visit,
            _ => NodeInterest::DescendOnly,
        }
    }

    fn enter(&mut self, node: TestNode, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.events.push(Event::Enter(node.0));
        if u16::from(facts.kind) == 4 {
            Ok(WalkDecision::DescendStructuralOnly)
        } else {
            Ok(WalkDecision::Descend)
        }
    }

    fn enter_ancestor(
        &mut self,
        node: TestNode,
        kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        self.events
            .push(Event::EnterAncestor(node.0, u16::from(kind)));
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, node: TestNode) {
        self.events.push(Event::Leave(node.0));
    }

    fn visit_leaf(&mut self, node: TestNode, _facts: NodeFacts) -> Result<(), WalkError> {
        self.events.push(Event::Leaf(node.0));
        Ok(())
    }
}

fn sample_tree() -> TestFlatTree {
    TestFlatTree {
        entries: vec![
            PreorderNodeEntry {
                kind: KindBits(1),
                is_leaf: Flag::Lowered,
                subtree_end: PreorderSubtreeEnd(6),
            },
            PreorderNodeEntry {
                kind: KindBits(2),
                is_leaf: Flag::Lowered,
                subtree_end: PreorderSubtreeEnd(4),
            },
            PreorderNodeEntry {
                kind: KindBits(0),
                is_leaf: Flag::Raised,
                subtree_end: PreorderSubtreeEnd(3),
            },
            PreorderNodeEntry {
                kind: KindBits(3),
                is_leaf: Flag::Raised,
                subtree_end: PreorderSubtreeEnd(4),
            },
            PreorderNodeEntry {
                kind: KindBits(4),
                is_leaf: Flag::Lowered,
                subtree_end: PreorderSubtreeEnd(6),
            },
            PreorderNodeEntry {
                kind: KindBits(5),
                is_leaf: Flag::Raised,
                subtree_end: PreorderSubtreeEnd(6),
            },
        ],
    }
}

/// Shared behavioral contract for any [`FlatPreorderServicePort`] implementation.
fn check(mut subject: impl FlatPreorderServicePort) {
    assert_eq!(subject.walk(), Ok(()));
}

#[test]
fn flat_preorder_walk_honors_interest_ancestor_structural_and_balanced_leaves() {
    let tree = sample_tree();
    let mut visitor = RecordingVisitor { events: Vec::new() };
    check(factory::new(Off, &tree, &mut visitor));
    assert_eq!(
        visitor.events,
        vec![
            Event::EnterAncestor(0, 1),
            Event::Leaf(2),
            Event::Enter(4),
            Event::Leaf(5),
            Event::Leave(4),
            Event::Leave(0),
        ]
    );
}
