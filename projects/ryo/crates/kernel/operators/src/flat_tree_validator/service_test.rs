//! Unit tests for `FlatTreeValidatorService`.

use super::factory;
use super::interface::FlatTreeValidatorServicePort;
use instrumentation::Off;
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::flat_tree_validator::interface_test;
use ryo_parser::tree::errors::{InvariantError, SiblingPosition};
use ryo_parser::tree::schema::{NodeIndex, SOURCE_OFFSET_ZERO, SourceOffset};
use ryo_parser::tree::types::{FlatNode, FlatNodeParts, FlatTree, ParserSource, SourceSpan};

fn node_index(raw: usize) -> NodeIndex {
    NodeIndex::try_from(raw).expect("valid test node index")
}

fn flat_node(
    start: u32,
    end: u32,
    subtree_end: usize,
    sibling_position: SiblingPosition,
) -> FlatNode<u8, u8> {
    FlatNode::from(FlatNodeParts {
        kind: 0_u8,
        field: 0_u8,
        span: SourceSpan {
            start: SourceOffset::from(start),
            end: SourceOffset::from(end),
        },
        subtree_end: node_index(subtree_end),
        sibling_position,
    })
}

/// Shared contract proof exercised by unit tests.
fn check(subject: &impl FlatTreeValidatorServicePort) {
    interface_test::verify_flat_tree_validator_contract(subject);

    let root = [flat_node(0_u32, 2_u32, 1_usize, SiblingPosition::Only)];
    assert_eq!(
        subject.check_flat_tree(FlatTree::from(root.as_slice()), ParserSource::from("ok")),
        Ok(())
    );
    assert_eq!(
        subject.validate_monotonic_spans(
            ParserSource::from("ok"),
            [SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(2_u32),
            }],
        ),
        Ok(())
    );
}

#[test]
fn flat_tree_validator_satisfies_contract_and_delegation() {
    let validator = factory::new(Off);
    check(&validator);
}

#[test]
fn flat_tree_validator_handles_deep_overflow_spill_pop_respill_and_rejects_depth_66_errors() {
    let validator = factory::new(Off);
    let source_text = "x".repeat(100_usize);
    let source = ParserSource::from(source_text.as_str());

    // Valid tree:
    // - node 0 (depth 0): root [0..100) with 2 children:
    //   - branch A (nodes 1..=66, depth 1..=66, [0..50)): spills inline_frames (64) -> overflow (65, 66)
    //   - pops back across 66 -> 64 -> 63 -> ... -> 1
    //   - branch B (nodes 67..=131, depth 1..=65, [50..100)): re-spills inline_frames (64) -> overflow (65)
    let mut valid = Vec::with_capacity(132_usize);
    valid.push(flat_node(0_u32, 100_u32, 132_usize, SiblingPosition::Only));
    for depth in 1_usize..=66_usize {
        let pos = if depth == 1_usize {
            SiblingPosition::First
        } else {
            SiblingPosition::Only
        };
        valid.push(flat_node(0_u32, 50_u32, 67_usize, pos));
    }
    for depth in 1_usize..=65_usize {
        let pos = if depth == 1_usize {
            SiblingPosition::Last
        } else {
            SiblingPosition::Only
        };
        valid.push(flat_node(50_u32, 100_u32, 132_usize, pos));
    }
    assert_eq!(
        validator.validate_flat_tree(FlatTree::from(valid.as_slice()), source),
        Ok(()),
        "valid depth-66 spill + pop + depth-65 re-spill tree must pass"
    );

    // Corruption 1: child at depth 66 escapes its depth-65 parent's span [0..50) -> [0..51).
    let mut escaped = valid.clone();
    escaped[66_usize] = flat_node(0_u32, 51_u32, 67_usize, SiblingPosition::Only);
    assert_eq!(
        validator.validate_flat_tree(FlatTree::from(escaped.as_slice()), source),
        Err(InvariantError::ChildEscapesParentSpan {
            parent: 65_u32,
            child: 66_u32,
            parent_start: 0_u32,
            parent_end: 50_u32,
            child_start: 0_u32,
            child_end: 51_u32,
        }),
        "child span escaping parent at depth 66 (in overflow_frames) must fail"
    );

    // Corruption 2: non-monotonic sibling leaves at depth 66 (indices 66 and 67 under parent 65).
    let mut non_monotonic = Vec::with_capacity(68_usize);
    non_monotonic.push(flat_node(0_u32, 50_u32, 68_usize, SiblingPosition::Only));
    for _depth in 1_usize..=65_usize {
        non_monotonic.push(flat_node(0_u32, 50_u32, 68_usize, SiblingPosition::Only));
    }
    non_monotonic.push(flat_node(10_u32, 20_u32, 67_usize, SiblingPosition::First));
    non_monotonic.push(flat_node(5_u32, 15_u32, 68_usize, SiblingPosition::Last));
    assert_eq!(
        validator.validate_flat_tree(FlatTree::from(non_monotonic.as_slice()), source),
        Err(InvariantError::NonMonotonicSiblingSpan {
            previous: 66_u32,
            next: 67_u32,
            previous_end: 20_u32,
            next_start: 5_u32,
        }),
        "non-monotonic sibling spans at depth 66 (in overflow_frames) must fail"
    );
}
