//! Contract verifier and reference test validator for `FlatTreeValidatorServicePort`.

use super::interface::FlatTreeValidatorServicePort;
use crate::tree::errors::{InvariantError, SiblingPosition};
use crate::tree::schema::{NODE_INDEX_ROOT, NodeIndex, SOURCE_OFFSET_ZERO, SourceOffset};
use crate::tree::types::{FlatNode, FlatNodeParts, FlatTree, ParserSource, SourceSpan};
use crate::tree::types_test;

/// Reference test-only [`FlatTreeValidatorServicePort`] for standalone parser tests and test consumers.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReferenceFlatTreeValidator;

impl FlatTreeValidatorServicePort for ReferenceFlatTreeValidator {
    fn validate_flat_tree<K, F>(
        &self,
        tree: FlatTree<'_, K, F>,
        source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy,
    {
        types_test::validate_flat_tree(tree, source)
    }

    fn validate_monotonic_spans(
        &self,
        source: ParserSource<'_>,
        spans: impl IntoIterator<Item = SourceSpan>,
    ) -> Result<(), InvariantError> {
        types_test::validate_monotonic_spans(source, spans)
    }
}

/// Test-only [`FlatTreeValidatorServicePort`] that deterministically rejects flat trees or auxiliary spans
/// to verify DIP wiring and pre-walk abort behavior in provider adapters.
#[derive(Clone, Copy, Debug)]
pub enum RejectingFlatTreeValidator {
    /// Reject every `validate_flat_tree` call with [`InvariantError::EmptyTree`].
    RejectTree,
    /// Accept `validate_flat_tree` and reject every `validate_monotonic_spans` call with [`InvariantError::EmptyTree`].
    RejectSpans,
}

impl FlatTreeValidatorServicePort for RejectingFlatTreeValidator {
    fn validate_flat_tree<K, F>(
        &self,
        _tree: FlatTree<'_, K, F>,
        _source: ParserSource<'_>,
    ) -> Result<(), InvariantError>
    where
        K: Copy,
        F: Copy,
    {
        match self {
            Self::RejectTree => Err(InvariantError::EmptyTree),
            Self::RejectSpans => Ok(()),
        }
    }

    fn validate_monotonic_spans(
        &self,
        _source: ParserSource<'_>,
        _spans: impl IntoIterator<Item = SourceSpan>,
    ) -> Result<(), InvariantError> {
        match self {
            Self::RejectTree => Ok(()),
            Self::RejectSpans => Err(InvariantError::EmptyTree),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ContractKind {
    Root,
    Child,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ContractField {
    None,
}

fn node_index(raw: u32) -> NodeIndex {
    match NodeIndex::try_from(raw) {
        Ok(index) => index,
        Err(err) => panic!("invalid contract node index {raw}: {err}"),
    }
}

/// Exercise any [`FlatTreeValidatorServicePort`] implementation across valid and invalid inputs.
///
/// # Panics
/// Panics if the validator disagrees with any structural, UTF-8, containment, or monotonicity invariant.
pub fn verify_flat_tree_validator_contract(validator: &impl FlatTreeValidatorServicePort) {
    let valid_nodes = [
        FlatNode::from(FlatNodeParts {
            kind: ContractKind::Root,
            field: ContractField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(4_u32),
            },
            subtree_end: node_index(3_u32),
            sibling_position: SiblingPosition::Only,
        }),
        FlatNode::from(FlatNodeParts {
            kind: ContractKind::Child,
            field: ContractField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(2_u32),
            },
            subtree_end: node_index(2_u32),
            sibling_position: SiblingPosition::First,
        }),
        FlatNode::from(FlatNodeParts {
            kind: ContractKind::Child,
            field: ContractField::None,
            span: SourceSpan {
                start: SourceOffset::from(2_u32),
                end: SourceOffset::from(4_u32),
            },
            subtree_end: node_index(3_u32),
            sibling_position: SiblingPosition::Last,
        }),
    ];
    assert_eq!(
        validator.validate_flat_tree(FlatTree::from(valid_nodes.as_slice()), ParserSource::from("abcd")),
        Ok(())
    );

    let empty: [FlatNode<ContractKind, ContractField>; 0] = [];
    assert_eq!(
        validator.validate_flat_tree(FlatTree::from(empty.as_slice()), ParserSource::from("")),
        Err(InvariantError::EmptyTree)
    );

    let bad_utf8 = [FlatNode::from(FlatNodeParts {
        kind: ContractKind::Root,
        field: ContractField::None,
        span: SourceSpan {
            start: SourceOffset::from(1_u32),
            end: SourceOffset::from(4_u32),
        },
        subtree_end: node_index(1_u32),
        sibling_position: SiblingPosition::Only,
    })];
    assert_eq!(
        validator.validate_flat_tree(
            FlatTree::from(bad_utf8.as_slice()),
            ParserSource::from("\u{1F680}"),
        ),
        Err(InvariantError::NonUtf8Boundary {
            index: u32::from(NODE_INDEX_ROOT),
            offset: 1_u32,
        })
    );

    let escaped_span = [
        FlatNode::from(FlatNodeParts {
            kind: ContractKind::Root,
            field: ContractField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(2_u32),
            },
            subtree_end: node_index(2_u32),
            sibling_position: SiblingPosition::Only,
        }),
        FlatNode::from(FlatNodeParts {
            kind: ContractKind::Child,
            field: ContractField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SourceOffset::from(3_u32),
            },
            subtree_end: node_index(2_u32),
            sibling_position: SiblingPosition::Only,
        }),
    ];
    assert_eq!(
        validator.validate_flat_tree(
            FlatTree::from(escaped_span.as_slice()),
            ParserSource::from("abcd"),
        ),
        Err(InvariantError::ChildEscapesParentSpan {
            parent: 0_u32,
            child: 1_u32,
            parent_start: 0_u32,
            parent_end: 2_u32,
            child_start: 0_u32,
            child_end: 3_u32,
        })
    );

    assert_eq!(
        validator.validate_monotonic_spans(
            ParserSource::from("abcd"),
            [
                SourceSpan {
                    start: SOURCE_OFFSET_ZERO,
                    end: SourceOffset::from(2_u32),
                },
                SourceSpan {
                    start: SourceOffset::from(2_u32),
                    end: SourceOffset::from(4_u32),
                },
            ],
        ),
        Ok(())
    );
    assert_eq!(
        validator.validate_monotonic_spans(
            ParserSource::from("abcd"),
            [
                SourceSpan {
                    start: SourceOffset::from(2_u32),
                    end: SourceOffset::from(3_u32),
                },
                SourceSpan {
                    start: SourceOffset::from(1_u32),
                    end: SourceOffset::from(2_u32),
                },
            ],
        ),
        Err(InvariantError::NonMonotonicSiblingSpan {
            previous: 0_u32,
            next: 1_u32,
            previous_end: 2_u32,
            next_start: 1_u32,
        })
    );
}

#[test]
fn reference_validator_satisfies_contract() {
    verify_flat_tree_validator_contract(&ReferenceFlatTreeValidator);
    let empty: [FlatNode<ContractKind, ContractField>; 0] = [];
    assert_eq!(
        RejectingFlatTreeValidator::RejectTree
            .validate_flat_tree(FlatTree::from(empty.as_slice()), ParserSource::from("")),
        Err(InvariantError::EmptyTree),
        "RejectTree must reject flat-tree validation",
    );
    assert_eq!(
        RejectingFlatTreeValidator::RejectSpans
            .validate_monotonic_spans(ParserSource::from(""), core::iter::empty()),
        Err(InvariantError::EmptyTree),
        "RejectSpans must reject monotonic-span validation",
    );
}
