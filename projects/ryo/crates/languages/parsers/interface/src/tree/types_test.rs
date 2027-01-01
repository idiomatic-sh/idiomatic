//! Unit tests for checked indices, offsets, 16-byte `FlatNode` layout, `FlatTree`, and `FlatTreeBuilder`.

use super::errors::{InvariantError, ParseError, SiblingPosition};
use super::factory;
use super::interface::TreeServicePort as _;
use super::schema::{DEFAULT_WALK_STACK_CAPACITY, NO_NODE, NodeIndex, SourceOffset};
use super::types::{
    BufferCapacity, BuilderCapacity, ByteOffset, FlatNode, FlatNodeParts, FlatTree,
    FlatTreeBuilder, LeafClass, NodeCount, ParserSource, SiblingLink, SiblingPresence, SourceSpan,
};
use instrumentation::Off;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum SampleKind {
    Root,
    List,
    Atom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum SampleField {
    None,
    Item,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
enum WideKind {
    Doc,
}

fn build_sample_list()
-> Result<(FlatTreeBuilder<SampleKind, SampleField>, [NodeIndex; 4]), ParseError> {
    let svc = factory::new(Off);
    let mut builder = svc.builder_with_capacity(BuilderCapacity {
        nodes: BufferCapacity::from(16_usize),
        frames: BufferCapacity::from(4_usize),
    });
    let root_handle = svc.open_node(
        &mut builder,
        SampleKind::Root,
        SampleField::None,
        SourceOffset::ZERO,
    )?;
    assert_eq!(
        root_handle.index(),
        NodeIndex::ROOT,
        "root handle starts at index 0"
    );
    let list_handle = svc.open_node(
        &mut builder,
        SampleKind::List,
        SampleField::None,
        SourceOffset::ZERO,
    )?;
    let first_atom = svc.push_leaf(
        &mut builder,
        SampleKind::Atom,
        SampleField::Item,
        SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(2_u32)),
    )?;
    let second_atom = svc.push_leaf(
        &mut builder,
        SampleKind::Atom,
        SampleField::Item,
        SourceSpan::range(SourceOffset::from(3_u32), SourceOffset::from(4_u32)),
    )?;
    let third_atom = svc.push_leaf(
        &mut builder,
        SampleKind::Atom,
        SampleField::Item,
        SourceSpan::range(SourceOffset::from(5_u32), SourceOffset::from(6_u32)),
    )?;
    let end = SourceOffset::from(7_u32);
    let list_idx = svc.close_node(&mut builder, list_handle, end)?;
    let root_idx = svc.close_node(&mut builder, root_handle, end)?;
    assert_eq!(root_idx, NodeIndex::ROOT, "closing root returns ROOT");
    Ok((builder, [list_idx, first_atom, second_atom, third_atom]))
}

#[test]
fn flat_node_size_succeeds_at_sixteen_bytes() {
    let wide = FlatNode::from(FlatNodeParts {
        kind: WideKind::Doc,
        field: SampleField::None,
        span: SourceSpan::empty_at(SourceOffset::ZERO),
        subtree_end: NodeIndex::ROOT,
        sibling_position: SiblingPosition::Only,
    });
    assert_eq!(wide.kind(), WideKind::Doc, "wide node retains kind");
    assert_eq!(
        size_of::<FlatNode<SampleKind, SampleField>>(),
        16_usize,
        "1-byte Kind + 1-byte Field FlatNode must pack into 16 bytes"
    );
    assert_eq!(
        size_of::<FlatNode<WideKind, SampleField>>(),
        16_usize,
        "2-byte Kind + 1-byte Field FlatNode must still pack into 16 bytes"
    );
}

#[test]
fn checked_index_and_offset_conversions_succeed() {
    assert_eq!(
        NodeIndex::try_from(0_u32),
        Ok(NodeIndex::ROOT),
        "index 0 maps to ROOT"
    );
    assert_eq!(
        NodeIndex::try_from(NO_NODE),
        Err(ParseError::NodeIndexOverflow {
            index: usize::try_from(NO_NODE).unwrap_or(usize::MAX),
        }),
        "NO_NODE sentinel must be rejected"
    );
    assert_eq!(
        NodeIndex::try_from(usize::MAX),
        Err(ParseError::NodeIndexOverflow { index: usize::MAX }),
        "usize::MAX must overflow NodeIndex"
    );
    let last_valid = match NodeIndex::try_from(NO_NODE - 1_u32) {
        Ok(idx) => idx,
        Err(err) => {
            assert_eq!(err, ParseError::EmptyTree, "NO_NODE - 1 must be valid");
            return;
        }
    };
    assert!(
        matches!(
            last_valid.checked_next(),
            Err(ParseError::NodeIndexOverflow { .. })
        ),
        "checked_next past NO_NODE - 1 must overflow"
    );

    let offset = SourceOffset::from(42_u32);
    assert_eq!(u32::from(offset), 42_u32, "SourceOffset round-trips u32");
    assert_eq!(
        offset.to_byte_offset(),
        Ok(ByteOffset::from(42_usize)),
        "SourceOffset converts to ByteOffset"
    );
    if usize::BITS > 32_u32 {
        assert!(
            matches!(
                SourceOffset::try_from(usize::MAX),
                Err(ParseError::SourceTooLarge { .. })
            ),
            "usize::MAX exceeds 32-bit SourceOffset on 64-bit targets"
        );
    }

    assert_eq!(
        u32::from(SiblingLink::None),
        NO_NODE,
        "SiblingLink::None encodes as NO_NODE"
    );
    assert_eq!(
        SiblingLink::from(NO_NODE),
        SiblingLink::None,
        "NO_NODE decodes to SiblingLink::None"
    );
    let link = SiblingLink::from(NodeIndex::ROOT);
    assert_eq!(
        SiblingLink::from(u32::from(link)),
        SiblingLink::Node(NodeIndex::ROOT),
        "valid SiblingLink round-trips through u32"
    );
}

#[test]
fn builder_sibling_linking_succeeds() {
    let svc = factory::new(Off);
    let Ok((mut builder, [list_idx, first_atom, second_atom, third_atom])) = build_sample_list()
    else {
        assert_eq!(0_u32, 1_u32, "sample list must build");
        return;
    };
    let Ok(tree) = builder.finish() else {
        assert_eq!(0_u32, 1_u32, "finish must succeed");
        return;
    };
    assert_eq!(
        tree.node_count(),
        NodeCount::from(5_usize),
        "tree has 5 nodes"
    );
    assert_eq!(
        builder.nodes().len(),
        5_usize,
        "builder.nodes matches tree length"
    );
    assert_eq!(
        tree.first_child(NodeIndex::ROOT),
        Ok(SiblingLink::Node(list_idx)),
        "root first child is list"
    );
    assert_eq!(
        tree.next_sibling(NodeIndex::ROOT),
        Ok(SiblingLink::None),
        "root has no next sibling"
    );
    assert_eq!(
        tree.first_child(list_idx),
        Ok(SiblingLink::Node(first_atom)),
        "list first child is first atom"
    );
    assert_eq!(
        tree.next_sibling(first_atom),
        Ok(SiblingLink::Node(second_atom)),
        "first atom links to second atom in O(1)"
    );
    assert_eq!(
        tree.next_sibling(second_atom),
        Ok(SiblingLink::Node(third_atom)),
        "second atom links to third atom in O(1)"
    );
    assert_eq!(
        tree.next_sibling(third_atom),
        Ok(SiblingLink::None),
        "third atom has no following sibling"
    );
    svc.reset_builder(
        &mut builder,
        BuilderCapacity {
            nodes: BufferCapacity::from(4_usize),
            frames: BufferCapacity::from(2_usize),
        },
    );
    assert!(
        builder.retained_capacity() <= BufferCapacity::from(8_usize),
        "reset must clear and shrink combined node + frame builder capacity"
    );
    assert_eq!(
        usize::from(builder.retained_capacity()),
        usize::from(builder.retained_node_capacity())
            + usize::from(builder.retained_frame_capacity()),
        "retained_capacity equals sum of node and frame buffer capacities"
    );
}

#[test]
fn builder_retained_capacity_and_deep_frame_shrink_succeed() {
    let svc = factory::new(Off);
    let frame_heavy: FlatTreeBuilder<SampleKind, SampleField> =
        svc.builder_with_capacity(BuilderCapacity {
            nodes: BufferCapacity::from(0_usize),
            frames: BufferCapacity::from(64_usize),
        });
    assert!(
        frame_heavy.retained_frame_capacity() >= BufferCapacity::from(64_usize),
        "frame-only builder retains frame capacity"
    );
    assert!(
        frame_heavy.retained_capacity() >= BufferCapacity::from(64_usize),
        "retained_capacity includes open-frame Vec capacity even when nodes capacity is 0"
    );

    let mut deep: FlatTreeBuilder<SampleKind, SampleField> =
        svc.builder_with_capacity(BuilderCapacity {
            nodes: BufferCapacity::from(256_usize),
            frames: BufferCapacity::from(256_usize),
        });
    let mut handles = Vec::with_capacity(200_usize);
    for _ in 0_usize..200_usize {
        let Ok(handle) = svc.open_node(
            &mut deep,
            SampleKind::List,
            SampleField::None,
            SourceOffset::ZERO,
        ) else {
            assert_eq!(0_u32, 1_u32, "deep open_node must succeed");
            return;
        };
        handles.push(handle);
    }
    assert!(
        deep.retained_frame_capacity() >= BufferCapacity::from(200_usize),
        "deep nesting grows transient open-frame buffer"
    );
    while let Some(handle) = handles.pop() {
        assert_eq!(
            svc.close_node(&mut deep, handle, SourceOffset::ZERO),
            Ok(handle.index()),
            "deep close_node must return closed handle index"
        );
    }
    assert!(
        deep.retained_frame_capacity() <= BufferCapacity::from(DEFAULT_WALK_STACK_CAPACITY),
        "closing root automatically shrinks transient open-frame scratch to DEFAULT_WALK_STACK_CAPACITY"
    );
    let Ok(validated_deep) = svc.finish_builder(&mut deep, ParserSource::from("")) else {
        assert_eq!(0_u32, 1_u32, "finish_builder must succeed");
        return;
    };
    assert_eq!(
        validated_deep.node_count(),
        NodeCount::from(200_usize),
        "finish_builder returns validated 200-node tree"
    );
}

#[test]
fn tree_checked_lookups_and_text_slicing_succeed() {
    let source = ParserSource::from("(a b c)");
    let Ok((builder, [_list_idx, _first, second_atom, _third])) = build_sample_list() else {
        assert_eq!(0_u32, 1_u32, "sample list must build");
        return;
    };
    let Ok(tree) = builder.finish() else {
        assert_eq!(0_u32, 1_u32, "finish must succeed");
        return;
    };
    let Ok(root) = tree.root() else {
        assert_eq!(0_u32, 1_u32, "root must exist");
        return;
    };
    assert_eq!(root.kind(), SampleKind::Root, "root kind matches");
    assert_eq!(root.field(), SampleField::None, "root field matches");
    assert_eq!(
        root.leaf_class(NodeIndex::ROOT),
        LeafClass::Branch,
        "root is a branch"
    );
    let Ok(second_node) = tree.get_node(second_atom) else {
        assert_eq!(0_u32, 1_u32, "second atom must exist");
        return;
    };
    assert_eq!(
        second_node.sibling_position(),
        SiblingPosition::Middle,
        "second atom is Middle"
    );
    assert_eq!(
        second_node.sibling_position().has_prev(),
        SiblingPresence::Present,
        "Middle has previous sibling"
    );
    assert_eq!(
        second_node.sibling_position().has_next(),
        SiblingPresence::Present,
        "Middle has next sibling"
    );
    assert_eq!(
        second_node.leaf_class(second_atom),
        LeafClass::Leaf,
        "atom is a leaf"
    );
    assert_eq!(
        tree.slice_text(second_atom, source),
        Ok(ParserSource::from("b")),
        "slice_text returns exact UTF-8 slice"
    );
    assert_eq!(
        <&str>::from(source),
        "(a b c)",
        "ParserSource round-trips &str"
    );

    let Ok(out_of_bounds) = NodeIndex::try_from(99_u32) else {
        assert_eq!(99_u32, 0_u32, "99 must convert to NodeIndex");
        return;
    };
    assert_eq!(
        tree.get_node(out_of_bounds),
        Err(InvariantError::NodeOutOfBounds {
            index: 99_u32,
            len: 5_usize,
        }),
        "checked get_node must fail loudly on out-of-bounds index"
    );

    let Ok(validated) = tree.validate(source) else {
        assert_eq!(0_u32, 1_u32, "valid tree must construct ValidatedFlatTree");
        return;
    };
    assert_eq!(
        validated.node_count(),
        NodeCount::from(5_usize),
        "ValidatedFlatTree preserves node_count"
    );
    assert_eq!(
        validated.slice_text(second_atom, source),
        Ok(ParserSource::from("b")),
        "ValidatedFlatTree delegates slice_text"
    );
    let empty_nodes: [FlatNode<SampleKind, SampleField>; 0] = [];
    assert_eq!(
        FlatTree::from(empty_nodes.as_slice()).validate(source),
        Err(InvariantError::EmptyTree),
        "ValidatedFlatTree rejects empty slices"
    );
}

#[test]
fn builder_refuses_unbalanced_unclosed_and_empty_trees() {
    let svc = factory::new(Off);
    let mut builder: FlatTreeBuilder<SampleKind, SampleField> = svc.empty_builder();
    assert_eq!(
        builder.finish(),
        Err(ParseError::EmptyTree),
        "empty builder cannot finish"
    );
    let empty_tree: FlatTree<'_, SampleKind, SampleField> = FlatTree::from(&[][..]);
    assert_eq!(
        empty_tree.root(),
        Err(InvariantError::EmptyTree),
        "empty FlatTree root must return EmptyTree"
    );

    let Ok(root_h) = svc.open_node(
        &mut builder,
        SampleKind::Root,
        SampleField::None,
        SourceOffset::ZERO,
    ) else {
        assert_eq!(0_u32, 1_u32, "open root must succeed");
        return;
    };
    let Ok(child_h) = svc.open_node(
        &mut builder,
        SampleKind::List,
        SampleField::None,
        SourceOffset::ZERO,
    ) else {
        assert_eq!(0_u32, 1_u32, "open child must succeed");
        return;
    };
    assert_eq!(
        svc.close_node(&mut builder, root_h, SourceOffset::ZERO),
        Err(ParseError::UnbalancedBuilderFrame {
            expected: u32::from(child_h.index()),
            actual: u32::from(root_h.index()),
        }),
        "closing outer frame before inner frame must fail"
    );
    assert_eq!(
        builder.finish(),
        Err(ParseError::UnclosedBuilderFrames { remaining: 2_usize }),
        "finishing with open frames must fail"
    );

    let parse_err = ParseError::from(InvariantError::EmptyTree);
    assert!(
        matches!(
            parse_err,
            ParseError::InvalidTree(InvariantError::EmptyTree)
        ),
        "InvariantError converts cleanly into ParseError::InvalidTree"
    );
    assert_ne!(
        parse_err.to_string(),
        "",
        "ParseError Display produces non-empty message"
    );
}

#[test]
fn builder_single_pass_update_and_extension_helpers_succeed() {
    let svc = factory::new(Off);
    let source = ParserSource::from("(a)  ");
    let mut builder = svc.empty_builder();
    svc.reserve_nodes(&mut builder, BufferCapacity::from(4_usize));
    svc.reserve_nodes_exact(&mut builder, BufferCapacity::from(8_usize));
    assert_eq!(builder.next_index(), Ok(NodeIndex::ROOT));
    assert_eq!(builder.node_count(), NodeCount::from(0_usize));

    let root = svc
        .open_node(
            &mut builder,
            SampleKind::List,
            SampleField::None,
            SourceOffset::from(1_u32),
        )
        .expect("open root");
    svc.set_open_kind(&mut builder, root, SampleKind::Root)
        .expect("retag root");
    svc.update_open_span(
        &mut builder,
        root,
        SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(3_u32)),
    )
    .expect("update open span");
    let leaf = svc
        .push_leaf(
            &mut builder,
            SampleKind::Atom,
            SampleField::Item,
            SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(2_u32)),
        )
        .expect("push leaf");
    assert_eq!(
        builder.node_span(leaf),
        Ok(SourceSpan::range(
            SourceOffset::from(1_u32),
            SourceOffset::from(2_u32),
        ))
    );
    assert_eq!(
        builder.get_node(leaf).expect("leaf").kind(),
        SampleKind::Atom
    );
    assert_eq!(
        svc.close_node_with_span(
            &mut builder,
            root,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(3_u32)),
        ),
        Ok(NodeIndex::ROOT)
    );
    svc.extend_node_end(&mut builder, NodeIndex::ROOT, SourceOffset::from(5_u32))
        .expect("extend end to EOF whitespace");
    assert_eq!(builder.as_tree().node_count(), NodeCount::from(2_usize));
    let validated = svc
        .finish_builder(&mut builder, source)
        .expect("validated tree after EOF extension");
    assert_eq!(
        validated.root().expect("root").span(),
        SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(5_u32))
    );
}
