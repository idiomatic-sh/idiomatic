//! Unit tests covering `DraftService`, `TreeArena` cycle prevention, detaching, span propagation,
//! iterative O(1)-stack flattening, and bounded scratch release.

use super::factory;
use super::interface::DraftServicePort;
use super::types::{ArenaDraftNode, AttachState, FlattenStep, FlattenTarget, TreeArena};
use crate::tree::errors::{InvariantError, ParseError};
use crate::tree::factory as tree_factory;
use crate::tree::interface::TreeServicePort as _;
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{
    BufferCapacity, LeafClass, NodeCount, ParserSource, SiblingLink, SourceSpan,
};
use instrumentation::Off;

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

/// Shared contract check exercised against every `DraftServicePort` implementation.
fn check(service: &impl DraftServicePort) {
    let tree_svc = tree_factory::new(Off);
    let mut arena: TreeArena<TestKind, TestField, TestOp> = service.empty_arena();
    let root = service
        .alloc(
            &mut arena,
            TestKind::Root,
            TestField::None,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
            TestOp::None,
        )
        .expect("root");
    let branch = service
        .alloc(
            &mut arena,
            TestKind::Leaf,
            TestField::None,
            SourceSpan::empty_at(SourceOffset::from(1_u32)),
            TestOp::None,
        )
        .expect("branch");
    let leaf = service
        .alloc(
            &mut arena,
            TestKind::Leaf,
            TestField::Left,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
            TestOp::Plus,
        )
        .expect("leaf");
    service.update_draft_node(
        service.get_mut(&mut arena, branch).expect("branch mut"),
        TestKind::Branch,
        TestField::Right,
        SourceSpan::empty_at(SourceOffset::from(1_u32)),
    );
    service
        .append_child(&mut arena, root, branch)
        .expect("link branch");
    service
        .append_child(&mut arena, branch, leaf)
        .expect("link leaf");

    service
        .propagate_arena_spans(&mut arena, root)
        .expect("propagate");
    let mut builder = tree_svc.empty_builder();
    let mut target = FlattenTarget {
        arena: &mut arena,
        builder: &mut builder,
    };
    service.flatten_arena(root, &mut target).expect("flatten");
    let validated = tree_svc
        .finish_builder(&mut builder, ParserSource::from("ab"))
        .expect("validate");
    assert_eq!(validated.node_count(), NodeCount::from(3_usize));
    assert_eq!(
        validated
            .get_node(NodeIndex::try_from(1_usize).expect("idx"))
            .expect("branch")
            .span(),
        SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32))
    );
}

#[test]
fn draft_service_satisfies_contract() {
    let service = factory::new(Off, tree_factory::new(Off));
    check(&service);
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
    let service = factory::new(Off, tree_factory::new(Off));
    let mut arena: TreeArena<TestKind, TestField> = service.empty_arena();
    let root = service
        .alloc(
            &mut arena,
            TestKind::Root,
            TestField::None,
            SourceSpan::range(SourceOffset::from(0_u32), SourceOffset::from(4_u32)),
            (),
        )
        .expect("alloc root");
    let leaf = service
        .alloc(
            &mut arena,
            TestKind::Leaf,
            TestField::None,
            SourceSpan::range(SourceOffset::from(0_u32), SourceOffset::from(2_u32)),
            (),
        )
        .expect("alloc leaf");
    assert_eq!(
        service.append_child(&mut arena, root, root),
        Err(ParseError::InvalidTree(InvariantError::InvalidSubtreeEnd {
            index: 0_u32,
            subtree_end: 0_u32,
            node_count: 2_usize,
        }))
    );
    service
        .append_child_with_field(&mut arena, root, leaf, TestField::Left)
        .expect("first attach succeeds");
    assert_eq!(
        arena.get(leaf).expect("leaf").attach_state(),
        AttachState::Attached
    );
    assert_eq!(
        service.append_child(&mut arena, root, leaf),
        Err(ParseError::InvalidTree(InvariantError::InvalidSubtreeEnd {
            index: 0_u32,
            subtree_end: 1_u32,
            node_count: 2_usize,
        }))
    );
}

#[test]
fn draft_arena_node_mutators_and_span_expansion_succeed() {
    let service = factory::new(Off, tree_factory::new(Off));
    let mut arena: TreeArena<TestKind, TestField, TestOp> = service.empty_arena();
    let node = service
        .alloc(
            &mut arena,
            TestKind::Leaf,
            TestField::None,
            SourceSpan::range(SourceOffset::from(2_u32), SourceOffset::from(4_u32)),
            TestOp::None,
        )
        .expect("alloc node");
    {
        let slot = service.get_mut(&mut arena, node).expect("slot");
        service.set_node_meta(slot, TestOp::Plus);
        *service.meta_mut(slot) = TestOp::None;
        service.set_node_start(slot, SourceOffset::from(1_u32));
        service.set_node_end(slot, SourceOffset::from(5_u32));
    }
    assert_eq!(
        arena.span(node).expect("span"),
        SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(5_u32))
    );
    service
        .expand_span(
            &mut arena,
            node,
            SourceSpan::range(SourceOffset::from(0_u32), SourceOffset::from(6_u32)),
        )
        .expect("expand_span");
    service
        .expand_end(&mut arena, node, SourceOffset::from(9_u32))
        .expect("expand_end");
    assert_eq!(
        arena.span(node).expect("expanded span"),
        SourceSpan::range(SourceOffset::from(0_u32), SourceOffset::from(9_u32))
    );
}

#[test]
fn draft_arena_detach_and_reattach_preserves_invariants() {
    let tree_svc = tree_factory::new(Off);
    let service = factory::new(Off, tree_svc.clone());
    let source = "a+b";
    let mut arena: TreeArena<TestKind, TestField, TestOp> = service.empty_arena();
    let wrapper = service
        .alloc(
            &mut arena,
            TestKind::Branch,
            TestField::None,
            SourceSpan::range(SourceOffset::from(0_u32), SourceOffset::from(1_u32)),
            TestOp::None,
        )
        .expect("wrapper");
    let lhs = service
        .alloc(
            &mut arena,
            TestKind::Leaf,
            TestField::None,
            SourceSpan::range(SourceOffset::from(0_u32), SourceOffset::from(1_u32)),
            TestOp::None,
        )
        .expect("lhs");
    let rhs = service
        .alloc(
            &mut arena,
            TestKind::Leaf,
            TestField::None,
            SourceSpan::range(SourceOffset::from(2_u32), SourceOffset::from(3_u32)),
            TestOp::None,
        )
        .expect("rhs");
    service
        .append_child(&mut arena, wrapper, lhs)
        .expect("attach lhs to wrapper");
    service
        .append_child(&mut arena, wrapper, rhs)
        .expect("attach rhs to wrapper");
    assert_eq!(
        service
            .detach_last_child(&mut arena, wrapper)
            .expect("detach rhs"),
        SiblingLink::Node(rhs)
    );
    assert_eq!(
        service
            .detach_first_child(&mut arena, wrapper)
            .expect("detach lhs"),
        SiblingLink::Node(lhs)
    );
    assert_eq!(
        arena.get(wrapper).expect("wrapper").leaf_class(),
        LeafClass::Leaf
    );

    let root = service
        .alloc(
            &mut arena,
            TestKind::Root,
            TestField::None,
            SourceSpan::range(SourceOffset::from(0_u32), SourceOffset::from(3_u32)),
            TestOp::Plus,
        )
        .expect("root");
    service
        .append_child_with_field(&mut arena, root, lhs, TestField::Left)
        .expect("reattach lhs");
    service
        .append_child_with_field(&mut arena, root, rhs, TestField::Right)
        .expect("reattach rhs");

    let mut builder = tree_svc.empty_builder();
    let mut emitted_ops = Vec::new();
    let mut emitted_parents = Vec::new();
    service
        .begin_flatten(&mut arena, root)
        .expect("begin_flatten");
    let mut target = FlattenTarget {
        arena: &mut arena,
        builder: &mut builder,
    };
    while let FlattenStep::Emitted(ev) = service.step_flatten(&mut target).expect("step_flatten") {
        emitted_ops.push(ev.node.meta());
        emitted_parents.push(ev.parent_index);
    }
    let validated = tree_svc
        .finish_builder(&mut builder, ParserSource::from(source))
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
    let tree_svc = tree_factory::new(Off);
    let service = factory::new(Off, tree_svc.clone());
    let depth = 1_500_usize;
    let source = "x".repeat(4_usize);
    let mut arena: TreeArena<TestKind, TestField> = service.empty_arena();
    let root = service
        .alloc(
            &mut arena,
            TestKind::Root,
            TestField::None,
            SourceSpan::range(SourceOffset::from(0_u32), SourceOffset::from(4_u32)),
            (),
        )
        .expect("root");
    let mut parent = root;
    for _ in 0_usize..depth {
        let branch = service
            .alloc(
                &mut arena,
                TestKind::Branch,
                TestField::None,
                SourceSpan::empty_at(SourceOffset::from(2_u32)),
                (),
            )
            .expect("branch");
        service
            .append_child(&mut arena, parent, branch)
            .expect("link branch");
        parent = branch;
    }
    let leaf = service
        .alloc(
            &mut arena,
            TestKind::Leaf,
            TestField::None,
            SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(3_u32)),
            (),
        )
        .expect("leaf");
    service
        .append_child(&mut arena, parent, leaf)
        .expect("link leaf");

    service
        .propagate_arena_spans(&mut arena, root)
        .expect("propagate spans");
    let mut builder = tree_svc.empty_builder();
    {
        let mut target = FlattenTarget {
            arena: &mut arena,
            builder: &mut builder,
        };
        service
            .flatten_arena(root, &mut target)
            .expect("flatten deep");
    }
    let validated = tree_svc
        .finish_builder(&mut builder, ParserSource::from(source.as_str()))
        .expect("validate deep");
    assert_eq!(validated.node_count(), NodeCount::from(depth + 2_usize));
    let first_branch = validated
        .get_node(NodeIndex::try_from(1_usize).expect("idx"))
        .expect("first branch");
    assert_eq!(
        first_branch.span(),
        SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(3_u32))
    );

    service.release_scratch(
        &mut arena,
        BufferCapacity::from(64_usize),
        BufferCapacity::from(16_usize),
    );
    assert!(usize::from(arena.retained_node_capacity()) <= 64_usize);
    assert!(usize::from(arena.retained_flatten_stack_capacity()) <= 16_usize);
    assert!(usize::from(arena.retained_span_stack_capacity()) <= 16_usize);
}
