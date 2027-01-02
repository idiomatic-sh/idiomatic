//! Unit tests verifying display messages, variants, and conversions for `InvariantError` and `ParseError`.

use super::errors::{InvariantError, ParseError, SiblingPosition};

#[test]
fn invariant_and_parse_errors_format_and_match_every_variant() {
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
    let mut invariant_tags = Vec::new();
    for error in invariant_variants {
        assert_ne!(error.to_string(), "");
        assert_eq!(ParseError::from(error), ParseError::InvalidTree(error));
        let tag = match error {
            InvariantError::EmptyTree => "empty",
            InvariantError::NodeCountOverflow { .. } => "node_count_overflow",
            InvariantError::SourceLengthOverflow { .. } => "source_length_overflow",
            InvariantError::RootSubtreeMismatch { .. } => "root_subtree_mismatch",
            InvariantError::RootHasSiblings { .. } => "root_has_siblings",
            InvariantError::NodeOutOfBounds { .. } => "node_out_of_bounds",
            InvariantError::InvertedSpan { .. } => "inverted_span",
            InvariantError::SpanOutOfSourceBounds { .. } => "span_out_of_source_bounds",
            InvariantError::NonUtf8Boundary { .. } => "non_utf8_boundary",
            InvariantError::InvalidSubtreeEnd { .. } => "invalid_subtree_end",
            InvariantError::ChildEscapesParentSubtree { .. } => "child_escapes_parent_subtree",
            InvariantError::ChildEscapesParentSpan { .. } => "child_escapes_parent_span",
            InvariantError::NonMonotonicSiblingSpan { .. } => "non_monotonic_sibling_span",
            InvariantError::InvalidSiblingPosition { .. } => "invalid_sibling_position",
        };
        invariant_tags.push(tag);
    }
    assert_eq!(invariant_tags.len(), invariant_variants.len());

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
    let mut parse_tags = Vec::new();
    for error in parse_variants {
        assert_ne!(error.to_string(), "");
        let tag = match error {
            ParseError::Syntax { .. } => "syntax",
            ParseError::SourceTooLarge { .. } => "source_too_large",
            ParseError::NodeIndexOverflow { .. } => "node_index_overflow",
            ParseError::UnbalancedBuilderFrame { .. } => "unbalanced_builder_frame",
            ParseError::UnclosedBuilderFrames { .. } => "unclosed_builder_frames",
            ParseError::EmptyTree => "empty_tree",
            ParseError::InvalidTree(_) => "invalid_tree",
        };
        parse_tags.push(tag);
    }
    assert_eq!(parse_tags.len(), parse_variants.len());
}
