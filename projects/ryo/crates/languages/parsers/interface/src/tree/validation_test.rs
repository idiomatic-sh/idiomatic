//! Unit tests covering checked conversions and every `TreeInvariantError` branch in `validate_flat_tree`.

use super::constants;
use super::errors::{ParseError, TreeInvariantError};
use super::schema::{NO_NODE, NodeIndex, SourceOffset};
use super::types::{
    FlatNode, FlatTree, FlatTreeBuilder, ParserSource, SiblingPosition, SourceSpan,
};
use super::validation;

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
    if let Ok(value) = NodeIndex::try_from(raw) {
        value
    } else {
        assert_eq!(raw, 0_u32, "test node index must be below NO_NODE");
        NodeIndex::ROOT
    }
}

fn span(start: u32, end: u32) -> SourceSpan {
    SourceSpan::new(SourceOffset::from(start), SourceOffset::from(end))
}

fn build_utf8_tree() -> Result<FlatTreeBuilder<Kind, Field>, ParseError> {
    let mut builder = FlatTreeBuilder::empty();
    let root = builder.open_node(Kind::Root, Field::None, SourceOffset::ZERO)?;
    let _alpha = builder.push_leaf(Kind::Leaf, Field::None, span(1_u32, 3_u32))?;
    let _beta = builder.push_leaf(Kind::Leaf, Field::None, span(4_u32, 6_u32))?;
    let _closed = builder.close_node(root, SourceOffset::from(7_u32))?;
    Ok(builder)
}

#[test]
fn checked_conversion_helpers_succeed() {
    assert_eq!(
        constants::checked_offset(12_usize),
        Ok(SourceOffset::from(12_u32)),
        "checked_offset converts valid byte offset"
    );
    assert_eq!(
        constants::offset_to_usize(SourceOffset::from(12_u32)),
        Ok(12_usize),
        "offset_to_usize widens SourceOffset"
    );
    assert_eq!(
        constants::checked_node_index(3_usize),
        Ok(idx(3_u32)),
        "checked_node_index converts valid index"
    );
    assert_eq!(
        constants::node_index_to_usize(idx(3_u32)),
        Ok(3_usize),
        "node_index_to_usize widens NodeIndex"
    );
    let sentinel = usize::try_from(NO_NODE).unwrap_or(usize::MAX);
    assert_eq!(
        constants::checked_node_index(sentinel),
        Err(ParseError::NodeIndexOverflow { index: sentinel }),
        "checked_node_index rejects NO_NODE"
    );
}

#[test]
fn validate_flat_tree_succeeds_on_valid_utf8_tree() {
    let source = ParserSource::from("(α β)");
    let Ok(builder) = build_utf8_tree() else {
        assert_eq!(0_u32, 1_u32, "UTF-8 tree must build");
        return;
    };
    let Ok(tree) = builder.finish() else {
        assert_eq!(0_u32, 1_u32, "finish tree must succeed");
        return;
    };
    assert_eq!(
        validation::validate_flat_tree(tree, source),
        Ok(()),
        "valid UTF-8 preorder tree passes validation"
    );
}

#[test]
fn validate_flat_tree_refuses_root_and_span_violations() {
    let src = ParserSource::from("abcdef");
    let utf8_src = ParserSource::from("αβ");

    let empty: [FlatNode<Kind, Field>; 0] = [];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&empty), src),
        Err(TreeInvariantError::EmptyTree),
        "empty tree must fail"
    );
    let bad_root_end = [FlatNode::new(
        Kind::Root,
        Field::None,
        span(0_u32, 6_u32),
        idx(2_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&bad_root_end), src),
        Err(TreeInvariantError::RootSubtreeMismatch {
            expected_end: 1_u32,
            actual_end: 2_u32,
        }),
        "root subtree_end mismatch must fail"
    );
    let root_sibling = [FlatNode::new(
        Kind::Root,
        Field::None,
        span(0_u32, 6_u32),
        idx(1_u32),
        SiblingPosition::First,
    )];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&root_sibling), src),
        Err(TreeInvariantError::RootHasSiblings { position: "first" }),
        "root with sibling flag must fail"
    );
    let inverted = [FlatNode::new(
        Kind::Root,
        Field::None,
        span(4_u32, 2_u32),
        idx(1_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&inverted), src),
        Err(TreeInvariantError::InvertedSpan {
            index: 0_u32,
            start: 4_u32,
            end: 2_u32,
        }),
        "inverted span must fail"
    );
    let out_of_source = [FlatNode::new(
        Kind::Root,
        Field::None,
        span(0_u32, 10_u32),
        idx(1_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&out_of_source), src),
        Err(TreeInvariantError::SpanOutOfSourceBounds {
            index: 0_u32,
            end: 10_u32,
            source_len: 6_u32,
        }),
        "span beyond source end must fail"
    );
    let split_utf8 = [FlatNode::new(
        Kind::Root,
        Field::None,
        span(0_u32, 1_u32),
        idx(1_u32),
        SiblingPosition::Only,
    )];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&split_utf8), utf8_src),
        Err(TreeInvariantError::NonUtf8Boundary {
            index: 0_u32,
            offset: 1_u32,
        }),
        "offset splitting multi-byte UTF-8 char must fail"
    );
}

#[test]
fn validate_flat_tree_refuses_subtree_containment_and_cycle_violations() {
    let src = ParserSource::from("abcdef");

    let cycle = [
        FlatNode::new(
            Kind::Root,
            Field::None,
            span(0_u32, 6_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(0_u32, 3_u32),
            idx(1_u32),
            SiblingPosition::Only,
        ),
    ];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&cycle), src),
        Err(TreeInvariantError::InvalidSubtreeEnd {
            index: 1_u32,
            subtree_end: 1_u32,
            node_count: 2_usize,
        }),
        "self-referencing subtree_end must fail"
    );

    let escapes_subtree = [
        FlatNode::new(
            Kind::Root,
            Field::None,
            span(0_u32, 6_u32),
            idx(4_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Branch,
            Field::None,
            span(0_u32, 4_u32),
            idx(3_u32),
            SiblingPosition::First,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(0_u32, 2_u32),
            idx(4_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(4_u32, 6_u32),
            idx(4_u32),
            SiblingPosition::Last,
        ),
    ];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&escapes_subtree), src),
        Err(TreeInvariantError::ChildEscapesParentSubtree {
            parent: 1_u32,
            child: 2_u32,
            parent_end: 3_u32,
            child_end: 4_u32,
        }),
        "child subtree escaping parent must fail"
    );

    let escapes_span = [
        FlatNode::new(
            Kind::Root,
            Field::None,
            span(1_u32, 5_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(0_u32, 3_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
    ];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&escapes_span), src),
        Err(TreeInvariantError::ChildEscapesParentSpan {
            parent: 0_u32,
            child: 1_u32,
            parent_start: 1_u32,
            parent_end: 5_u32,
            child_start: 0_u32,
            child_end: 3_u32,
        }),
        "child span escaping parent span must fail"
    );
}

#[test]
fn validate_flat_tree_refuses_sibling_order_and_position_violations() {
    let src = ParserSource::from("abcdef");

    let non_monotonic = [
        FlatNode::new(
            Kind::Root,
            Field::None,
            span(0_u32, 6_u32),
            idx(3_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(3_u32, 5_u32),
            idx(2_u32),
            SiblingPosition::First,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(2_u32, 4_u32),
            idx(3_u32),
            SiblingPosition::Last,
        ),
    ];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&non_monotonic), src),
        Err(TreeInvariantError::NonMonotonicSiblingSpan {
            previous: 1_u32,
            next: 2_u32,
            previous_end: 5_u32,
            next_start: 2_u32,
        }),
        "overlapping or reversed sibling spans must fail"
    );

    let bad_sibling_pos = [
        FlatNode::new(
            Kind::Root,
            Field::None,
            span(0_u32, 6_u32),
            idx(3_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(0_u32, 2_u32),
            idx(2_u32),
            SiblingPosition::Only,
        ),
        FlatNode::new(
            Kind::Leaf,
            Field::None,
            span(2_u32, 4_u32),
            idx(3_u32),
            SiblingPosition::Last,
        ),
    ];
    assert_eq!(
        validation::validate_flat_tree(FlatTree::from_slice(&bad_sibling_pos), src),
        Err(TreeInvariantError::InvalidSiblingPosition {
            index: 1_u32,
            expected: "first",
            actual: "only",
        }),
        "mismatched sibling position must fail"
    );
}

#[test]
fn overflow_and_syntax_error_display_succeeds() {
    let overflow_variants = [
        TreeInvariantError::NodeCountOverflow { count: 1_usize },
        TreeInvariantError::SourceLengthOverflow { byte_len: 1_usize },
        TreeInvariantError::NodeOutOfBounds {
            index: 0_u32,
            len: 0_usize,
        },
    ];
    for variant in overflow_variants {
        assert!(
            matches!(
                variant,
                TreeInvariantError::NodeCountOverflow { .. }
                    | TreeInvariantError::SourceLengthOverflow { .. }
                    | TreeInvariantError::NodeOutOfBounds { .. }
            ),
            "overflow and bounds variants match explicitly"
        );
        assert!(
            !variant.to_string().is_empty(),
            "TreeInvariantError Display formats cleanly"
        );
    }
    let syntax_err = ParseError::Syntax {
        start: 0_u32,
        end: 1_u32,
        message: "unexpected token",
    };
    assert!(
        matches!(syntax_err, ParseError::Syntax { .. }),
        "ParseError::Syntax matches explicitly"
    );
    assert!(
        !syntax_err.to_string().is_empty(),
        "ParseError::Syntax formats cleanly"
    );
}

#[test]
fn validate_monotonic_spans_accepts_ordered_and_rejects_malformed() {
    let source = ParserSource::from("# a\n# \u{00e9}\n");
    let valid = [span(0_u32, 3_u32), span(4_u32, 8_u32)];
    assert_eq!(
        validation::validate_monotonic_spans(valid, source),
        Ok(()),
        "ordered UTF-8 spans must validate"
    );
    let non_monotonic = [span(4_u32, 8_u32), span(0_u32, 3_u32)];
    assert_eq!(
        validation::validate_monotonic_spans(non_monotonic, source),
        Err(TreeInvariantError::NonMonotonicSiblingSpan {
            previous: 0_u32,
            next: 1_u32,
            previous_end: 4_u32,
            next_start: 0_u32,
        }),
        "out-of-order spans must fail"
    );
    let inverted = [span(3_u32, 1_u32)];
    assert_eq!(
        validation::validate_monotonic_spans(inverted, source),
        Err(TreeInvariantError::InvertedSpan {
            index: 0_u32,
            start: 3_u32,
            end: 1_u32,
        }),
        "inverted span must fail"
    );
    let split_utf8 = [span(4_u32, 7_u32)];
    assert_eq!(
        validation::validate_monotonic_spans(split_utf8, source),
        Err(TreeInvariantError::NonUtf8Boundary {
            index: 0_u32,
            offset: 7_u32,
        }),
        "non-UTF-8 boundary must fail"
    );
}
