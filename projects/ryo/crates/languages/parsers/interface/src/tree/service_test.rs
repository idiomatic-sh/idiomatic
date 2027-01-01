//! Unit tests for `TreeService` covering structural validation, monotonic spans, and builder finalization.

use super::errors::{InvariantError, ParseError, SiblingPosition};
use super::factory;
use super::interface::TreeServicePort;
use super::schema::{NodeIndex, SourceOffset};
use super::types::{
    FlatNode, FlatNodeParts, FlatTree, FlatTreeBuilder, NodeCount, ParserSource, SourceSpan,
};
use instrumentation::Off;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    Root,
    Branch,
    Leaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    None,
}

fn idx(raw: u32) -> NodeIndex {
    NodeIndex::try_from(raw).expect("valid test node index")
}

fn span(start: u32, end: u32) -> SourceSpan {
    SourceSpan::range(SourceOffset::from(start), SourceOffset::from(end))
}

fn node(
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

fn build_utf8_tree(
    service: &impl TreeServicePort,
) -> Result<FlatTreeBuilder<Kind, Field>, ParseError> {
    let mut builder = service.empty_builder();
    let root = service.open_node(&mut builder, Kind::Root, Field::None, SourceOffset::ZERO)?;
    let _alpha = service.push_leaf(&mut builder, Kind::Leaf, Field::None, span(1_u32, 3_u32))?;
    let _beta = service.push_leaf(&mut builder, Kind::Leaf, Field::None, span(4_u32, 6_u32))?;
    let _closed = service.close_node(&mut builder, root, SourceOffset::from(7_u32))?;
    Ok(builder)
}

/// Shared contract check exercised against every `TreeServicePort` implementation.
fn check(service: &impl TreeServicePort) {
    let source = ParserSource::from("(α β)");
    let mut builder = build_utf8_tree(service).expect("UTF-8 tree must build");
    let tree = builder.finish().expect("finish tree");
    assert_eq!(service.validate_flat_tree(tree, source), Ok(()));
    let validated = service.validate_tree(tree, source).expect("validate_tree");
    assert_eq!(validated.node_count(), NodeCount::from(3_usize));
    let finished = service
        .finish_builder(&mut builder, source)
        .expect("finish_builder");
    assert_eq!(finished.node_count(), NodeCount::from(3_usize));

    let empty: [FlatNode<Kind, Field>; 0] = [];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(empty.as_slice()), source),
        Err(InvariantError::EmptyTree)
    );

    let comment_src = ParserSource::from("# a\n# \u{00e9}\n");
    assert_eq!(
        service.validate_monotonic_spans([span(0_u32, 3_u32), span(4_u32, 8_u32)], comment_src),
        Ok(())
    );
    assert_eq!(
        service.validate_monotonic_spans([span(4_u32, 8_u32), span(0_u32, 3_u32)], comment_src),
        Err(InvariantError::NonMonotonicSiblingSpan {
            previous: 0_u32,
            next: 1_u32,
            previous_end: 4_u32,
            next_start: 0_u32,
        })
    );
}

#[test]
fn tree_service_satisfies_contract() {
    let service = factory::new(Off);
    check(&service);
}

#[test]
fn tree_service_refuses_root_and_span_violations() {
    let service = factory::new(Off);
    let src = ParserSource::from("abcdef");
    let utf8_src = ParserSource::from("αβ");

    let bad_root_end = [node(
        Kind::Root,
        span(0_u32, 6_u32),
        idx(2_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(bad_root_end.as_slice()), src),
        Err(InvariantError::RootSubtreeMismatch {
            expected_end: 1_u32,
            actual_end: 2_u32,
        })
    );
    let root_sibling = [node(
        Kind::Root,
        span(0_u32, 6_u32),
        idx(1_u32),
        SiblingPosition::First,
    )];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(root_sibling.as_slice()), src),
        Err(InvariantError::RootHasSiblings {
            position: SiblingPosition::First,
        })
    );
    let inverted = [node(
        Kind::Root,
        span(4_u32, 2_u32),
        idx(1_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(inverted.as_slice()), src),
        Err(InvariantError::InvertedSpan {
            index: 0_u32,
            start: 4_u32,
            end: 2_u32,
        })
    );
    let out_of_source = [node(
        Kind::Root,
        span(0_u32, 10_u32),
        idx(1_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(out_of_source.as_slice()), src),
        Err(InvariantError::SpanOutOfSourceBounds {
            index: 0_u32,
            end: 10_u32,
            source_len: 6_u32,
        })
    );
    let split_utf8 = [node(
        Kind::Root,
        span(0_u32, 1_u32),
        idx(1_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(split_utf8.as_slice()), utf8_src),
        Err(InvariantError::NonUtf8Boundary {
            index: 0_u32,
            offset: 1_u32,
        })
    );
}

#[test]
fn tree_service_refuses_subtree_and_containment_violations() {
    let service = factory::new(Off);
    let src = ParserSource::from("abcdef");

    let cycle = [
        node(
            Kind::Root,
            span(0_u32, 6_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        node(
            Kind::Leaf,
            span(0_u32, 3_u32),
            idx(1_u32),
            SiblingPosition::Only,
        ),
    ];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(cycle.as_slice()), src),
        Err(InvariantError::InvalidSubtreeEnd {
            index: 1_u32,
            subtree_end: 1_u32,
            node_count: 2_usize,
        })
    );
    let escapes_subtree = [
        node(
            Kind::Root,
            span(0_u32, 6_u32),
            idx(4_u32),
            SiblingPosition::Only,
        ),
        node(
            Kind::Branch,
            span(0_u32, 4_u32),
            idx(3_u32),
            SiblingPosition::First,
        ),
        node(
            Kind::Leaf,
            span(0_u32, 2_u32),
            idx(4_u32),
            SiblingPosition::Only,
        ),
        node(
            Kind::Leaf,
            span(4_u32, 6_u32),
            idx(4_u32),
            SiblingPosition::Last,
        ),
    ];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(escapes_subtree.as_slice()), src),
        Err(InvariantError::ChildEscapesParentSubtree {
            parent: 1_u32,
            child: 2_u32,
            parent_end: 3_u32,
            child_end: 4_u32,
        })
    );
    let escapes_span = [
        node(
            Kind::Root,
            span(1_u32, 5_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        node(
            Kind::Leaf,
            span(0_u32, 3_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
    ];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(escapes_span.as_slice()), src),
        Err(InvariantError::ChildEscapesParentSpan {
            parent: 0_u32,
            child: 1_u32,
            parent_start: 1_u32,
            parent_end: 5_u32,
            child_start: 0_u32,
            child_end: 3_u32,
        })
    );
}

#[test]
fn tree_service_refuses_sibling_order_and_position_violations() {
    let service = factory::new(Off);
    let src = ParserSource::from("abcdef");

    let non_monotonic = [
        node(
            Kind::Root,
            span(0_u32, 6_u32),
            idx(3_u32),
            SiblingPosition::Only,
        ),
        node(
            Kind::Leaf,
            span(3_u32, 5_u32),
            idx(2_u32),
            SiblingPosition::First,
        ),
        node(
            Kind::Leaf,
            span(2_u32, 4_u32),
            idx(3_u32),
            SiblingPosition::Last,
        ),
    ];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(non_monotonic.as_slice()), src),
        Err(InvariantError::NonMonotonicSiblingSpan {
            previous: 1_u32,
            next: 2_u32,
            previous_end: 5_u32,
            next_start: 2_u32,
        })
    );
    let bad_sibling_pos = [
        node(
            Kind::Root,
            span(0_u32, 6_u32),
            idx(3_u32),
            SiblingPosition::Only,
        ),
        node(
            Kind::Leaf,
            span(0_u32, 2_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        node(
            Kind::Leaf,
            span(2_u32, 4_u32),
            idx(3_u32),
            SiblingPosition::Last,
        ),
    ];
    assert_eq!(
        service.validate_flat_tree(FlatTree::from(bad_sibling_pos.as_slice()), src),
        Err(InvariantError::InvalidSiblingPosition {
            index: 1_u32,
            expected: SiblingPosition::First,
            actual: SiblingPosition::Only,
        })
    );
}
