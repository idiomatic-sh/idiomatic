//! Unit tests covering [`DraftTreeArena`] layout, cycle prevention, detaching, span propagation,
//! iterative O(1)-stack flattening, and bounded scratch release.

use crate::draft::types::{ArenaDraftNode, DraftAttachState, DraftFlattenStep, DraftTreeArena};
use crate::tree::errors::{ParseError, TreeInvariantError};
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{
    BufferCapacity, FlatTreeBuilder, LeafClass, NodeCount, ParserSource, SiblingLink, SourceSpan,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum TestKind {
    Root,
    Branch,
    Leaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum TestField {
    None,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum TestOp {
    None,
    Plus,
}

#[test]
fn draft_node_stays_24_bytes() {
    assert_eq!(
        size_of::<ArenaDraftNode<TestKind, TestField, ()>>(),
        24_usize
    );
    assert_eq!(
        size_of::<ArenaDraftNode<TestKind, TestField, TestOp>>(),
        24_usize
    );
}

#[test]
fn draft_arena_rejects_self_link_and_double_attach() {
    let mut arena: DraftTreeArena<TestKind, TestField> = DraftTreeArena::empty();
    let root = arena
        .alloc(
            TestKind::Root,
            TestField::None,
            SourceSpan::new(SourceOffset::from(0_u32), SourceOffset::from(4_u32)),
            (),
        )
        .expect("alloc root");
    let leaf = arena
        .alloc(
            TestKind::Leaf,
            TestField::None,
            SourceSpan::new(SourceOffset::from(0_u32), SourceOffset::from(2_u32)),
            (),
        )
        .expect("alloc leaf");
    assert_eq!(
        arena.append_child(root, root),
        Err(ParseError::InvalidTree(
            TreeInvariantError::InvalidSubtreeEnd {
                index: 0_u32,
                subtree_end: 0_u32,
                node_count: 2_usize,
            }
        ))
    );
    arena
        .append_child_with_field(root, leaf, TestField::Left)
        .expect("first attach succeeds");
    assert_eq!(
        arena.get(leaf).expect("leaf").attach_state(),
        DraftAttachState::Attached
    );
    assert_eq!(
        arena.append_child(root, leaf),
        Err(ParseError::InvalidTree(
            TreeInvariantError::InvalidSubtreeEnd {
                index: 0_u32,
                subtree_end: 1_u32,
                node_count: 2_usize,
            }
        ))
    );
}

#[test]
fn draft_arena_node_mutators_and_span_expansion_succeed() {
    let mut arena: DraftTreeArena<TestKind, TestField, TestOp> = DraftTreeArena::empty();
    let node = arena
        .alloc(
            TestKind::Leaf,
            TestField::None,
            SourceSpan::new(SourceOffset::from(2_u32), SourceOffset::from(4_u32)),
            TestOp::None,
        )
        .expect("alloc node");
    {
        let slot = arena.get_mut(node).expect("slot");
        slot.set_meta(TestOp::Plus);
        *slot.meta_mut() = TestOp::None;
        slot.set_start(SourceOffset::from(1_u32));
        slot.set_end(SourceOffset::from(5_u32));
    }
    assert_eq!(
        arena.span(node).expect("span"),
        SourceSpan::new(SourceOffset::from(1_u32), SourceOffset::from(5_u32))
    );
    arena
        .expand_span(
            node,
            SourceSpan::new(SourceOffset::from(0_u32), SourceOffset::from(6_u32)),
        )
        .expect("expand_span");
    arena
        .expand_end(node, SourceOffset::from(9_u32))
        .expect("expand_end");
    assert_eq!(
        arena.span(node).expect("expanded span"),
        SourceSpan::new(SourceOffset::from(0_u32), SourceOffset::from(9_u32))
    );
}

#[test]
fn draft_arena_detach_and_reattach_preserves_invariants() {
    let source = "a+b";
    let mut arena: DraftTreeArena<TestKind, TestField, TestOp> = DraftTreeArena::empty();
    let wrapper = arena
        .alloc(
            TestKind::Branch,
            TestField::None,
            SourceSpan::new(SourceOffset::from(0_u32), SourceOffset::from(1_u32)),
            TestOp::None,
        )
        .expect("wrapper");
    let lhs = arena
        .alloc(
            TestKind::Leaf,
            TestField::None,
            SourceSpan::new(SourceOffset::from(0_u32), SourceOffset::from(1_u32)),
            TestOp::None,
        )
        .expect("lhs");
    let rhs = arena
        .alloc(
            TestKind::Leaf,
            TestField::None,
            SourceSpan::new(SourceOffset::from(2_u32), SourceOffset::from(3_u32)),
            TestOp::None,
        )
        .expect("rhs");
    arena
        .append_child(wrapper, lhs)
        .expect("attach lhs to wrapper");
    arena
        .append_child(wrapper, rhs)
        .expect("attach rhs to wrapper");
    assert_eq!(
        arena.detach_last_child(wrapper).expect("detach rhs"),
        SiblingLink::Node(rhs)
    );
    assert_eq!(
        arena.detach_first_child(wrapper).expect("detach lhs"),
        SiblingLink::Node(lhs)
    );
    assert_eq!(
        arena.get(wrapper).expect("wrapper").leaf_class(),
        LeafClass::Leaf
    );

    let root = arena
        .alloc(
            TestKind::Root,
            TestField::None,
            SourceSpan::new(SourceOffset::from(0_u32), SourceOffset::from(3_u32)),
            TestOp::Plus,
        )
        .expect("root");
    arena
        .append_child_with_field(root, lhs, TestField::Left)
        .expect("reattach lhs");
    arena
        .append_child_with_field(root, rhs, TestField::Right)
        .expect("reattach rhs");

    let mut builder = FlatTreeBuilder::empty();
    let mut emitted_ops = Vec::new();
    let mut emitted_parents = Vec::new();
    arena.begin_flatten(root).expect("begin_flatten");
    loop {
        match arena.step_flatten(&mut builder).expect("step_flatten") {
            DraftFlattenStep::Emitted(ev) => {
                emitted_ops.push(ev.node.meta());
                emitted_parents.push(ev.parent_index);
            }
            DraftFlattenStep::Done => break,
        }
    }
    let validated = builder
        .finish_and_validate(ParserSource::from(source))
        .expect("valid flat tree");
    assert_eq!(validated.node_count(), NodeCount::from(3_usize));
    assert_eq!(emitted_ops, vec![TestOp::Plus, TestOp::None, TestOp::None]);
    assert_eq!(
        emitted_parents,
        vec![NodeIndex::ROOT, NodeIndex::ROOT, NodeIndex::ROOT]
    );
}

#[test]
fn draft_arena_bottom_up_span_propagation_and_deep_stack_release() {
    let depth = 1_500_usize;
    let source = "x".repeat(4_usize);
    let mut arena: DraftTreeArena<TestKind, TestField> = DraftTreeArena::empty();
    let root = arena
        .alloc(
            TestKind::Root,
            TestField::None,
            SourceSpan::new(SourceOffset::from(0_u32), SourceOffset::from(4_u32)),
            (),
        )
        .expect("root");
    let mut parent = root;
    for _ in 0_usize..depth {
        let branch = arena
            .alloc(
                TestKind::Branch,
                TestField::None,
                SourceSpan::empty_at(SourceOffset::from(2_u32)),
                (),
            )
            .expect("branch");
        arena.append_child(parent, branch).expect("link branch");
        parent = branch;
    }
    let leaf = arena
        .alloc(
            TestKind::Leaf,
            TestField::None,
            SourceSpan::new(SourceOffset::from(1_u32), SourceOffset::from(3_u32)),
            (),
        )
        .expect("leaf");
    arena.append_child(parent, leaf).expect("link leaf");

    arena.propagate_spans(root).expect("propagate spans");
    let mut builder = FlatTreeBuilder::empty();
    arena
        .flatten_into(root, &mut builder)
        .expect("flatten deep");
    let validated = builder
        .finish_and_validate(ParserSource::from(source.as_str()))
        .expect("validate deep");
    assert_eq!(validated.node_count(), NodeCount::from(depth + 2_usize));
    let first_branch = validated
        .get_node(NodeIndex::try_from(1_usize).expect("idx"))
        .expect("first branch");
    assert_eq!(
        first_branch.span(),
        SourceSpan::new(SourceOffset::from(1_u32), SourceOffset::from(3_u32))
    );

    arena.release_scratch(
        BufferCapacity::from(64_usize),
        BufferCapacity::from(16_usize),
    );
    assert!(usize::from(arena.retained_node_capacity()) <= 64_usize);
    assert!(usize::from(arena.retained_flatten_stack_capacity()) <= 16_usize);
    assert!(usize::from(arena.retained_span_stack_capacity()) <= 16_usize);
}
