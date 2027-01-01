//! Unit tests verifying display messages and conversions for `InvariantError` and `ParseError`.

use super::errors::{InvariantError, ParseError, SiblingPosition};

#[test]
fn invariant_and_parse_errors_format_cleanly() {
    let invariant_variants = [
        InvariantError::EmptyTree,
        InvariantError::NodeCountOverflow { count: 1_usize },
        InvariantError::SourceLengthOverflow { byte_len: 1_usize },
        InvariantError::RootSubtreeMismatch {
            expected_end: 1_u32,
            actual_end: 2_u32,
        },
        InvariantError::RootHasSiblings {
            position: SiblingPosition::First,
        },
        InvariantError::NodeOutOfBounds {
            index: 1_u32,
            len: 1_usize,
        },
        InvariantError::InvertedSpan {
            index: 0_u32,
            start: 4_u32,
            end: 2_u32,
        },
        InvariantError::SpanOutOfSourceBounds {
            index: 0_u32,
            end: 10_u32,
            source_len: 6_u32,
        },
        InvariantError::NonUtf8Boundary {
            index: 0_u32,
            offset: 1_u32,
        },
        InvariantError::InvalidSubtreeEnd {
            index: 1_u32,
            subtree_end: 1_u32,
            node_count: 2_usize,
        },
        InvariantError::ChildEscapesParentSubtree {
            parent: 0_u32,
            child: 1_u32,
            parent_end: 2_u32,
            child_end: 3_u32,
        },
        InvariantError::ChildEscapesParentSpan {
            parent: 0_u32,
            child: 1_u32,
            parent_start: 1_u32,
            parent_end: 5_u32,
            child_start: 0_u32,
            child_end: 3_u32,
        },
        InvariantError::NonMonotonicSiblingSpan {
            previous: 1_u32,
            next: 2_u32,
            previous_end: 5_u32,
            next_start: 2_u32,
        },
        InvariantError::InvalidSiblingPosition {
            index: 1_u32,
            expected: SiblingPosition::First,
            actual: SiblingPosition::Only,
        },
    ];
    for error in invariant_variants {
        assert_ne!(error.to_string(), "");
        assert_eq!(ParseError::from(error), ParseError::InvalidTree(error));
    }

    assert_eq!(
        ParseError::from(InvariantError::NodeCountOverflow { count: 1_usize }),
        ParseError::InvalidTree(InvariantError::NodeCountOverflow { count: 1_usize })
    );
    assert_eq!(
        ParseError::from(InvariantError::SourceLengthOverflow { byte_len: 1_usize }),
        ParseError::InvalidTree(InvariantError::SourceLengthOverflow { byte_len: 1_usize })
    );

    let parse_variants = [
        ParseError::Syntax {
            start: 0_u32,
            end: 1_u32,
            message: "unexpected token",
        },
        ParseError::SourceTooLarge { byte_len: 1_usize },
        ParseError::NodeIndexOverflow { index: 1_usize },
        ParseError::UnbalancedBuilderFrame {
            expected: 1_u32,
            actual: 0_u32,
        },
        ParseError::UnclosedBuilderFrames { remaining: 2_usize },
        ParseError::EmptyTree,
        ParseError::InvalidTree(InvariantError::EmptyTree),
    ];
    for error in parse_variants {
        assert_ne!(error.to_string(), "");
    }
    assert!(matches!(
        parse_variants[0],
        ParseError::Syntax {
            start: 0_u32,
            end: 1_u32,
            ..
        }
    ));
}
