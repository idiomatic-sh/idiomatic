//! Unit tests for strictly iterative O(1)-stack `WalkService`.

use super::concepts::visitor::interface::VisitorServicePort;
use super::errors::FlatWalkError;
use super::factory;
use super::interface::WalkServicePort;
use super::types::{Control, Interest};
use crate::tree::errors::{InvariantError, ParseError, SiblingPosition};
use crate::tree::factory as tree_factory;
use crate::tree::interface::TreeServicePort as _;
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{
    FlatNode, FlatNodeParts, FlatTree, FlatTreeBuilder, ParserSource, SourceSpan,
};
use instrumentation::Off;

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

impl VisitorServicePort<Kind, Field> for RecordingVisitor {
    type Error = AbortCode;

    fn interest(&self, kind: Kind) -> Interest {
        match kind {
            Kind::Root | Kind::Keep | Kind::Leaf => Interest::Visit,
            Kind::Ancestor => Interest::AncestorsOnly,
            Kind::Transparent => Interest::DescendOnly,
            Kind::Skipped => Interest::SkipSubtree,
        }
    }

    fn enter(
        &mut self,
        index: NodeIndex,
        _node: FlatNode<Kind, Field>,
    ) -> Result<Control, Self::Error> {
        let raw = u32::from(index);
        if self.abort_on == Some(raw) {
            return Err(AbortCode(raw));
        }
        self.events.push(Event::Enter(raw));
        if self.skip_on_enter == Some(raw) {
            Ok(Control::SkipSubtree)
        } else {
            Ok(Control::Descend)
        }
    }

    fn enter_ancestor(&mut self, index: NodeIndex, _kind: Kind) -> Result<Control, Self::Error> {
        let raw = u32::from(index);
        if self.abort_on == Some(raw) {
            return Err(AbortCode(raw));
        }
        self.events.push(Event::EnterAncestor(raw));
        if self.skip_on_ancestor == Some(raw) {
            Ok(Control::SkipSubtree)
        } else {
            Ok(Control::Descend)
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
    SourceSpan::range(SourceOffset::from(start), SourceOffset::from(end))
}

fn build_mixed_tree() -> Result<(FlatTreeBuilder<Kind, Field>, NodeIndex), ParseError> {
    let tree_svc = tree_factory::new(Off);
    let mut builder = tree_svc.empty_builder();
    let root = tree_svc.open_node(&mut builder, Kind::Root, Field::None, SourceOffset::ZERO)?;
    let anc = tree_svc.open_node(
        &mut builder,
        Kind::Ancestor,
        Field::None,
        SourceOffset::ZERO,
    )?;
    let trans = tree_svc.open_node(
        &mut builder,
        Kind::Transparent,
        Field::None,
        SourceOffset::ZERO,
    )?;
    let _first_leaf =
        tree_svc.push_leaf(&mut builder, Kind::Leaf, Field::None, span(0_u32, 1_u32))?;
    let _closed_trans = tree_svc.close_node(&mut builder, trans, SourceOffset::from(1_u32))?;
    let _closed_anc = tree_svc.close_node(&mut builder, anc, SourceOffset::from(1_u32))?;

    let skipped = tree_svc.open_node(
        &mut builder,
        Kind::Skipped,
        Field::None,
        SourceOffset::from(1_u32),
    )?;
    let _skipped_leaf =
        tree_svc.push_leaf(&mut builder, Kind::Leaf, Field::None, span(1_u32, 2_u32))?;
    let _closed_skipped = tree_svc.close_node(&mut builder, skipped, SourceOffset::from(2_u32))?;

    let keep = tree_svc.open_node(
        &mut builder,
        Kind::Keep,
        Field::None,
        SourceOffset::from(2_u32),
    )?;
    let _kept_leaf =
        tree_svc.push_leaf(&mut builder, Kind::Leaf, Field::None, span(2_u32, 3_u32))?;
    let keep_idx = tree_svc.close_node(&mut builder, keep, SourceOffset::from(3_u32))?;
    let _closed_root = tree_svc.close_node(&mut builder, root, SourceOffset::from(3_u32))?;
    Ok((builder, keep_idx))
}

fn build_small_tree() -> Result<FlatTreeBuilder<Kind, Field>, ParseError> {
    let tree_svc = tree_factory::new(Off);
    let mut builder = tree_svc.empty_builder();
    let root = tree_svc.open_node(&mut builder, Kind::Root, Field::None, SourceOffset::ZERO)?;
    let _leaf = tree_svc.push_leaf(&mut builder, Kind::Leaf, Field::None, span(0_u32, 1_u32))?;
    let _closed_root = tree_svc.close_node(&mut builder, root, SourceOffset::from(1_u32))?;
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
        factory::new(Off, &mut visitor).walk_validated(validated),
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
        factory::new(Off, &mut skip_anc_visitor).walk_validated(validated),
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
        factory::new(Off, &mut visitor).walk(tree),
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

fn make_node(
    kind: Kind,
    node_span: SourceSpan,
    subtree_end: NodeIndex,
    sibling_position: SiblingPosition,
) -> FlatNode<Kind, Field> {
    FlatNode::from(FlatNodeParts {
        kind,
        field: Field::None,
        span: node_span,
        subtree_end,
        sibling_position,
    })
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
        factory::new(Off, &mut visitor).walk(FlatTree::from(empty.as_slice())),
        Err(FlatWalkError::InvalidTree(InvariantError::EmptyTree)),
        "empty tree must fail loudly instead of returning Ok(())"
    );

    let bad_root_end = [make_node(
        Kind::Root,
        span(0_u32, 1_u32),
        idx(5_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        factory::new(Off, &mut visitor).walk(FlatTree::from(bad_root_end.as_slice())),
        Err(FlatWalkError::InvalidTree(
            InvariantError::RootSubtreeMismatch {
                expected_end: 1_u32,
                actual_end: 5_u32,
            }
        )),
        "out-of-bounds root subtree_end must fail loudly instead of clamping"
    );

    let root_sibling = [make_node(
        Kind::Root,
        span(0_u32, 1_u32),
        idx(1_u32),
        SiblingPosition::First,
    )];
    assert_eq!(
        factory::new(Off, &mut visitor).walk(FlatTree::from(root_sibling.as_slice())),
        Err(FlatWalkError::InvalidTree(
            InvariantError::RootHasSiblings {
                position: SiblingPosition::First,
            }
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
        make_node(
            Kind::Root,
            span(0_u32, 2_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        make_node(
            Kind::Leaf,
            span(0_u32, 1_u32),
            idx(1_u32),
            SiblingPosition::Only,
        ),
    ];
    assert_eq!(
        factory::new(Off, &mut visitor).walk(FlatTree::from(self_cycle.as_slice())),
        Err(FlatWalkError::InvalidTree(
            InvariantError::InvalidSubtreeEnd {
                index: 1_u32,
                subtree_end: 1_u32,
                node_count: 2_usize,
            }
        )),
        "self-referencing subtree_end must fail loudly instead of clamping to next_after_self"
    );

    let child_oob_end = [
        make_node(
            Kind::Root,
            span(0_u32, 2_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        make_node(
            Kind::Leaf,
            span(0_u32, 1_u32),
            idx(9_u32),
            SiblingPosition::Only,
        ),
    ];
    assert_eq!(
        factory::new(Off, &mut visitor).walk(FlatTree::from(child_oob_end.as_slice())),
        Err(FlatWalkError::InvalidTree(
            InvariantError::InvalidSubtreeEnd {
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
        make_node(
            Kind::Root,
            span(0_u32, 3_u32),
            idx(4_u32),
            SiblingPosition::Only,
        ),
        make_node(
            Kind::Transparent,
            span(0_u32, 2_u32),
            idx(3_u32),
            SiblingPosition::First,
        ),
        make_node(
            Kind::Leaf,
            span(0_u32, 1_u32),
            idx(4_u32),
            SiblingPosition::Only,
        ),
        make_node(
            Kind::Leaf,
            span(2_u32, 3_u32),
            idx(4_u32),
            SiblingPosition::Last,
        ),
    ];
    assert_eq!(
        factory::new(Off, &mut visitor)
            .walk(FlatTree::from(escapes_descend_only_parent.as_slice())),
        Err(FlatWalkError::InvalidTree(
            InvariantError::ChildEscapesParentSubtree {
                parent: 1_u32,
                child: 2_u32,
                parent_end: 3_u32,
                child_end: 4_u32,
            }
        )),
        "child escaping DescendOnly parent subtree_end must fail loudly"
    );

    let err_display: FlatWalkError<u32> = FlatWalkError::from(InvariantError::EmptyTree);
    assert_ne!(
        err_display.to_string(),
        "",
        "FlatWalkError Display formats cleanly"
    );
}

/// Shared contract check exercised against every `WalkServicePort` implementation.
fn check(service: &mut impl WalkServicePort<Kind, Field, Error = AbortCode>) {
    let (builder, _) = build_mixed_tree().expect("mixed tree");
    let source = ParserSource::from("0123456");
    let tree = builder.finish().expect("finish");
    let validated = tree.validate(source).expect("validate");
    service.walk(tree).expect("walk");
    service.walk_validated(validated).expect("walk_validated");
}

#[test]
fn walk_service_satisfies_contract() {
    let mut visitor = RecordingVisitor {
        events: Vec::new(),
        abort_on: None,
        skip_on_enter: None,
        skip_on_ancestor: None,
    };
    let mut service = factory::new(Off, &mut visitor);
    check(&mut service);
    drop(service);
    assert_ne!(visitor.events, []);
}
