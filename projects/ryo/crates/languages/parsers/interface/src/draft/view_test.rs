//! Unit tests for pure read views on `ArenaDraftNode` and `TreeArena`.

use super::factory;
use super::interface::DraftServicePort as _;
use super::types::{AttachState, TreeArena};
use crate::tree::factory as tree_factory;
use crate::tree::schema::SourceOffset;
use crate::tree::types::{LeafClass, NodeCount, SiblingLink, SourceSpan};
use instrumentation::Off;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Root,
    Leaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    None,
}

#[test]
fn draft_view_exposes_links_spans_and_capacities() {
    let draft = factory::new(Off, tree_factory::new(Off));
    let mut arena: TreeArena<Kind, Field, u8> = draft.empty_arena();
    let root = draft
        .alloc(
            &mut arena,
            Kind::Root,
            Field::None,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(4_u32)),
            1_u8,
        )
        .expect("root");
    let leaf = draft
        .alloc(
            &mut arena,
            Kind::Leaf,
            Field::None,
            SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(3_u32)),
            2_u8,
        )
        .expect("leaf");
    draft.append_child(&mut arena, root, leaf).expect("link");

    assert_eq!(arena.node_count(), NodeCount::from(2_usize));
    assert!(usize::from(arena.retained_capacity()) >= 2_usize);
    let root_node = arena.get(root).expect("root node");
    assert_eq!(root_node.kind(), Kind::Root);
    assert_eq!(root_node.field(), Field::None);
    assert_eq!(root_node.meta(), 1_u8);
    assert_eq!(root_node.start(), SourceOffset::ZERO);
    assert_eq!(root_node.end(), SourceOffset::from(4_u32));
    assert_eq!(root_node.first_child(), SiblingLink::Node(leaf));
    assert_eq!(root_node.last_child(), SiblingLink::Node(leaf));
    assert_eq!(root_node.next_sibling(), SiblingLink::None);
    assert_eq!(root_node.attach_state(), AttachState::Detached);
    assert_eq!(root_node.leaf_class(), LeafClass::Branch);
    assert_eq!(
        arena.span(leaf).expect("leaf span"),
        SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(3_u32))
    );
}
