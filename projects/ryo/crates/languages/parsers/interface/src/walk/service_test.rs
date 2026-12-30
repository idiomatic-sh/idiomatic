//! Unit tests for strictly iterative O(1)-stack `FlatPreorderWalk`.

use super::errors::FlatWalkError;
use super::interface::FlatVisitorServicePort;
use super::types::{FlatPreorderWalk, WalkControl, WalkInterest};
use crate::tree::errors::{ParseError, TreeInvariantError};
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{
    FlatNode, FlatTree, FlatTreeBuilder, ParserSource, SiblingPosition, SourceSpan,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Root,
    Keep,
    Ancestor,
    Transparent,
    Skipped,
    Leaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Enter(u32),
    EnterAncestor(u32),
    VisitLeaf(u32),
    Leave(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AbortCode(u32);

struct RecordingVisitor {
    events: Vec<Event>,
    abort_on: Option<u32>,
    skip_on_enter: Option<u32>,
    skip_on_ancestor: Option<u32>,
}

impl FlatVisitorServicePort<Kind, Field> for RecordingVisitor {
    type Error = AbortCode;

    fn interest(&self, kind: Kind) -> WalkInterest {
        match kind {
            Kind::Root | Kind::Keep | Kind::Leaf => WalkInterest::Visit,
            Kind::Ancestor => WalkInterest::AncestorsOnly,
            Kind::Transparent => WalkInterest::DescendOnly,
            Kind::Skipped => WalkInterest::SkipSubtree,
        }
    }

    fn enter(
        &mut self,
        index: NodeIndex,
        _node: FlatNode<Kind, Field>,
    ) -> Result<WalkControl, Self::Error> {
        let raw = u32::from(index);
        if self.abort_on == Some(raw) {
            return Err(AbortCode(raw));
        }
        self.events.push(Event::Enter(raw));
        if self.skip_on_enter == Some(raw) {
            Ok(WalkControl::SkipSubtree)
        } else {
            Ok(WalkControl::Descend)
        }
    }

    fn enter_ancestor(
        &mut self,
        index: NodeIndex,
        _kind: Kind,
    ) -> Result<WalkControl, Self::Error> {
        let raw = u32::from(index);
        if self.abort_on == Some(raw) {
            return Err(AbortCode(raw));
        }
        self.events.push(Event::EnterAncestor(raw));
        if self.skip_on_ancestor == Some(raw) {
            Ok(WalkControl::SkipSubtree)
        } else {
            Ok(WalkControl::Descend)
        }
    }

    fn visit_leaf(
        &mut self,
        index: NodeIndex,
        _node: FlatNode<Kind, Field>,
    ) -> Result<(), Self::Error> {
        let raw = u32::from(index);
        if self.abort_on == Some(raw) {
            return Err(AbortCode(raw));
        }
        self.events.push(Event::VisitLeaf(raw));
        Ok(())
    }

    fn leave(&mut self, index: NodeIndex) {
        self.events.push(Event::Leave(u32::from(index)));
    }
}

fn span(start: u32, end: u32) -> SourceSpan {
    SourceSpan::new(SourceOffset::from(start), SourceOffset::from(end))
}

fn build_mixed_tree() -> Result<(FlatTreeBuilder<Kind, Field>, NodeIndex), ParseError> {
    let mut builder = FlatTreeBuilder::empty();
    let root = builder.open_node(Kind::Root, Field::None, SourceOffset::ZERO)?;
    let anc = builder.open_node(Kind::Ancestor, Field::None, SourceOffset::ZERO)?;
    let trans = builder.open_node(Kind::Transparent, Field::None, SourceOffset::ZERO)?;
    let _first_leaf = builder.push_leaf(Kind::Leaf, Field::None, span(0_u32, 1_u32))?;
    let _closed_trans = builder.close_node(trans, SourceOffset::from(1_u32))?;
    let _closed_anc = builder.close_node(anc, SourceOffset::from(1_u32))?;

    let skipped = builder.open_node(Kind::Skipped, Field::None, SourceOffset::from(1_u32))?;
    let _skipped_leaf = builder.push_leaf(Kind::Leaf, Field::None, span(1_u32, 2_u32))?;
    let _closed_skipped = builder.close_node(skipped, SourceOffset::from(2_u32))?;

    let keep = builder.open_node(Kind::Keep, Field::None, SourceOffset::from(2_u32))?;
    let _kept_leaf = builder.push_leaf(Kind::Leaf, Field::None, span(2_u32, 3_u32))?;
    let keep_idx = builder.close_node(keep, SourceOffset::from(3_u32))?;
    let _closed_root = builder.close_node(root, SourceOffset::from(3_u32))?;
    Ok((builder, keep_idx))
}

fn build_small_tree() -> Result<FlatTreeBuilder<Kind, Field>, ParseError> {
    let mut builder = FlatTreeBuilder::empty();
    let root = builder.open_node(Kind::Root, Field::None, SourceOffset::ZERO)?;
    let _leaf = builder.push_leaf(Kind::Leaf, Field::None, span(0_u32, 1_u32))?;
    let _closed_root = builder.close_node(root, SourceOffset::from(1_u32))?;
    Ok(builder)
}

#[test]
fn preorder_walk_succeeds_with_balanced_events_and_interest_filtering() {
    let Ok((builder, keep_idx)) = build_mixed_tree() else {
        assert_eq!(0_u32, 1_u32, "mixed tree must build");
        return;
    };
    let Ok(tree) = builder.finish() else {
        assert_eq!(0_u32, 1_u32, "finish must succeed");
        return;
    };
    let mut visitor = RecordingVisitor {
        events: Vec::new(),
        abort_on: None,
        skip_on_enter: Some(u32::from(keep_idx)),
        skip_on_ancestor: None,
    };
    let Ok(validated) = tree.validate(ParserSource::from("abc")) else {
        assert_eq!(0_u32, 1_u32, "mixed tree must validate");
        return;
    };
    assert_eq!(
        FlatPreorderWalk::from_validated(validated, &mut visitor).run(),
        Ok(()),
        "walk succeeds cleanly"
    );
    assert_eq!(
        visitor.events,
        vec![
            Event::Enter(0_u32),
            Event::EnterAncestor(1_u32),
            Event::VisitLeaf(3_u32),
            Event::Leave(1_u32),
            Event::Enter(6_u32),
            Event::Leave(0_u32),
        ],
        "interest filtering, Visit SkipSubtree (no Leave(6)), and Descend leave order match"
    );

    let mut skip_anc_visitor = RecordingVisitor {
        events: Vec::new(),
        abort_on: None,
        skip_on_enter: None,
        skip_on_ancestor: Some(1_u32),
    };
    assert_eq!(
        FlatPreorderWalk::from_validated(validated, &mut skip_anc_visitor).run(),
        Ok(()),
        "AncestorsOnly SkipSubtree walk succeeds cleanly"
    );
    assert_eq!(
        skip_anc_visitor.events,
        vec![
            Event::Enter(0_u32),
            Event::EnterAncestor(1_u32),
            Event::Enter(6_u32),
            Event::VisitLeaf(7_u32),
            Event::Leave(6_u32),
            Event::Leave(0_u32),
        ],
        "AncestorsOnly SkipSubtree skips descendants and omits Leave(1)"
    );
}

#[test]
fn preorder_walk_fails_when_visitor_fails() {
    let Ok(builder) = build_small_tree() else {
        assert_eq!(0_u32, 1_u32, "small tree must build");
        return;
    };
    let Ok(tree) = builder.finish() else {
        assert_eq!(0_u32, 1_u32, "finish must succeed");
        return;
    };
    let mut visitor = RecordingVisitor {
        events: Vec::new(),
        abort_on: Some(1_u32),
        skip_on_enter: None,
        skip_on_ancestor: None,
    };
    assert_eq!(
        FlatPreorderWalk::new(tree, &mut visitor).run(),
        Err(FlatWalkError::Visitor(AbortCode(1_u32))),
        "visitor error aborts walk immediately"
    );
    assert_eq!(
        visitor.events,
        vec![Event::Enter(0_u32)],
        "aborting inside an open ancestor skips leave callbacks for still-open ancestors"
    );
}

fn idx(raw: u32) -> NodeIndex {
    if let Ok(value) = NodeIndex::try_from(raw) {
        value
    } else {
        assert_eq!(raw, 0_u32, "test index must fit below NO_NODE");
        NodeIndex::ROOT
    }
}

#[test]
fn preorder_walk_refuses_corrupt_trees_without_clamping() {
    let mut visitor = RecordingVisitor {
        events: Vec::new(),
        abort_on: None,
        skip_on_enter: None,
        skip_on_ancestor: None,
    };

    let empty: [FlatNode<Kind, Field>; 0] = [];
    assert_eq!(
        FlatPreorderWalk::new(FlatTree::from_slice(&empty), &mut visitor).run(),
        Err(FlatWalkError::InvalidTree(TreeInvariantError::EmptyTree)),
        "empty tree must fail loudly instead of returning Ok(())"
    );

    let bad_root_end = [FlatNode::new(
        Kind::Root,
        Field::None,
        span(0_u32, 1_u32),
        idx(5_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        FlatPreorderWalk::new(FlatTree::from_slice(&bad_root_end), &mut visitor).run(),
        Err(FlatWalkError::InvalidTree(
            TreeInvariantError::RootSubtreeMismatch {
                expected_end: 1_u32,
                actual_end: 5_u32,
            }
        )),
        "out-of-bounds root subtree_end must fail loudly instead of clamping"
    );

    let root_sibling = [FlatNode::new(
        Kind::Root,
        Field::None,
        span(0_u32, 1_u32),
        idx(1_u32),
        SiblingPosition::First,
    )];
    assert_eq!(
        FlatPreorderWalk::new(FlatTree::from_slice(&root_sibling), &mut visitor).run(),
        Err(FlatWalkError::InvalidTree(
            TreeInvariantError::RootHasSiblings { position: "first" }
        )),
        "root claiming siblings must fail loudly"
    );
}

#[test]
fn preorder_walk_refuses_corrupt_child_subtrees_without_clamping() {
    let mut visitor = RecordingVisitor {
        events: Vec::new(),
        abort_on: None,
        skip_on_enter: None,
        skip_on_ancestor: None,
    };

    let self_cycle = [
        FlatNode::new(
            Kind::Root,
            Field::None,
            span(0_u32, 2_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(0_u32, 1_u32),
            idx(1_u32),
            SiblingPosition::Only,
        ),
    ];
    assert_eq!(
        FlatPreorderWalk::new(FlatTree::from_slice(&self_cycle), &mut visitor).run(),
        Err(FlatWalkError::InvalidTree(
            TreeInvariantError::InvalidSubtreeEnd {
                index: 1_u32,
                subtree_end: 1_u32,
                node_count: 2_usize,
            }
        )),
        "self-referencing subtree_end must fail loudly instead of clamping to next_after_self"
    );

    let child_oob_end = [
        FlatNode::new(
            Kind::Root,
            Field::None,
            span(0_u32, 2_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(0_u32, 1_u32),
            idx(9_u32),
            SiblingPosition::Only,
        ),
    ];
    assert_eq!(
        FlatPreorderWalk::new(FlatTree::from_slice(&child_oob_end), &mut visitor).run(),
        Err(FlatWalkError::InvalidTree(
            TreeInvariantError::InvalidSubtreeEnd {
                index: 1_u32,
                subtree_end: 9_u32,
                node_count: 2_usize,
            }
        )),
        "out-of-bounds child subtree_end must fail loudly instead of clamping to nodes.len()"
    );
}

#[test]
fn preorder_walk_refuses_child_escaping_descend_only_parent() {
    let mut visitor = RecordingVisitor {
        events: Vec::new(),
        abort_on: None,
        skip_on_enter: None,
        skip_on_ancestor: None,
    };
    let escapes_descend_only_parent = [
        FlatNode::new(
            Kind::Root,
            Field::None,
            span(0_u32, 3_u32),
            idx(4_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Transparent,
            Field::None,
            span(0_u32, 2_u32),
            idx(3_u32),
            SiblingPosition::First,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(0_u32, 1_u32),
            idx(4_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(2_u32, 3_u32),
            idx(4_u32),
            SiblingPosition::Last,
        ),
    ];
    assert_eq!(
        FlatPreorderWalk::new(
            FlatTree::from_slice(&escapes_descend_only_parent),
            &mut visitor
        )
        .run(),
        Err(FlatWalkError::InvalidTree(
            TreeInvariantError::ChildEscapesParentSubtree {
                parent: 1_u32,
                child: 2_u32,
                parent_end: 3_u32,
                child_end: 4_u32,
            }
        )),
        "child escaping DescendOnly parent subtree_end must fail loudly"
    );

    let err_display: FlatWalkError<u32> = FlatWalkError::from(TreeInvariantError::EmptyTree);
    assert!(
        !err_display.to_string().is_empty(),
        "FlatWalkError Display formats cleanly"
    );
}
