//! Unit tests for pure flat-tree read views (`FlatNode`, `FlatTree`, `ValidatedFlatTree`, `FlatTreeBuilder`).

use super::errors::{InvariantError, SiblingPosition};
use super::factory;
use super::interface::TreeServicePort as _;
use super::schema::{NodeIndex, SourceOffset};
use super::types::{LeafClass, NodeCount, ParserSource, SiblingLink, SiblingPresence, SourceSpan};
use instrumentation::Off;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Root,
    Atom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    None,
    Item,
}

#[test]
fn flat_tree_and_validated_views_read_nodes_and_slices_accurately() {
    let svc = factory::new(Off);
    let source = ParserSource::from("(a b)");
    let mut builder = svc.empty_builder();
    let root = svc
        .open_node(&mut builder, Kind::Root, Field::None, SourceOffset::ZERO)
        .expect("open root");
    let first = svc
        .push_leaf(
            &mut builder,
            Kind::Atom,
            Field::Item,
            SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(2_u32)),
        )
        .expect("first leaf");
    let second = svc
        .push_leaf(
            &mut builder,
            Kind::Atom,
            Field::Item,
            SourceSpan::range(SourceOffset::from(3_u32), SourceOffset::from(4_u32)),
        )
        .expect("second leaf");
    let _closed = svc
        .close_node(&mut builder, root, SourceOffset::from(5_u32))
        .expect("close root");

    let tree = builder.finish().expect("finish");
    assert_eq!(tree.node_count(), NodeCount::from(3_usize));
    assert_eq!(
        tree.first_child(NodeIndex::ROOT),
        Ok(SiblingLink::Node(first))
    );
    assert_eq!(tree.next_sibling(first), Ok(SiblingLink::Node(second)));
    assert_eq!(tree.next_sibling(second), Ok(SiblingLink::None));
    assert_eq!(tree.slice_text(first, source), Ok(ParserSource::from("a")));
    assert_eq!(
        tree.get_node(first).expect("first").leaf_class(first),
        LeafClass::Leaf
    );
    assert_eq!(
        tree.get_node(first)
            .expect("first")
            .sibling_position()
            .has_next(),
        SiblingPresence::Present
    );

    let validated = tree.validate(source).expect("validate");
    assert_eq!(validated.as_flat_tree(), tree);
    assert_eq!(validated.root().expect("root").kind(), Kind::Root);
    assert_eq!(
        validated.slice_text(second, source),
        Ok(ParserSource::from("b"))
    );
    assert_eq!(
        validated.get_node(NodeIndex::try_from(9_u32).expect("idx")),
        Err(InvariantError::NodeOutOfBounds {
            index: 9_u32,
            len: 3_usize,
        })
    );
    assert_eq!(SiblingPosition::Last.has_prev(), SiblingPresence::Present);
    assert_eq!(
        source.validate_monotonic_spans([SourceSpan::range(
            SourceOffset::ZERO,
            SourceOffset::from(5_u32)
        )]),
        Ok(())
    );
}
