//! Unit tests verifying display formatting and variant coverage for `ContractError`.

use super::errors::ContractError;
use crate::tree::errors::{InvariantError, ParseError};
use crate::tree::schema::{NODE_INDEX_ROOT, SOURCE_OFFSET_ZERO};
use crate::tree::types::{BufferCapacity, SourceSpan};

#[test]
fn contract_error_variants_format_and_match() {
    let variants = [
        ContractError::EmptyValidSamples,
        ContractError::ValidSampleRejected {
            sample_index: 0_usize,
            error: ParseError::EmptyTree,
        },
        ContractError::TreeInvariantFailed {
            sample_index: 0_usize,
            error: InvariantError::EmptyTree,
        },
        ContractError::NonDeterministicParse {
            sample_index: 0_usize,
            first_count: 1_usize,
            second_count: 2_usize,
        },
        ContractError::NonDeterministicNode {
            sample_index: 0_usize,
            node_index: NODE_INDEX_ROOT,
        },
        ContractError::MalformedSampleAccepted {
            sample_index: 0_usize,
        },
        ContractError::UnexpectedErrorCategory {
            sample_index: 0_usize,
            error: ParseError::EmptyTree,
        },
        ContractError::InvalidErrorSpan {
            sample_index: 0_usize,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end: SOURCE_OFFSET_ZERO,
            },
            source_len: 1_usize,
        },
        ContractError::DeepValidRejected {
            depth: 250_usize,
            error: ParseError::EmptyTree,
        },
        ContractError::DeepValidInvalidTree {
            depth: 250_usize,
            error: InvariantError::EmptyTree,
        },
        ContractError::DeepUnclosedAccepted { depth: 250_usize },
        ContractError::UnboundedStorageRetention {
            retained: BufferCapacity::from(10_usize),
            max_allowed: BufferCapacity::from(5_usize),
        },
        ContractError::ResilienceProbePanicked {
            case_index: 0_usize,
        },
    ];
    let mut tags = Vec::new();
    for error in variants {
        assert_ne!(error.to_string(), "");
        let tag = match error {
            ContractError::EmptyValidSamples => "empty_valid_samples",
            ContractError::ValidSampleRejected { .. } => "valid_sample_rejected",
            ContractError::TreeInvariantFailed { .. } => "tree_invariant_failed",
            ContractError::NonDeterministicParse { .. } => "non_deterministic_parse",
            ContractError::NonDeterministicNode { .. } => "non_deterministic_node",
            ContractError::MalformedSampleAccepted { .. } => "malformed_sample_accepted",
            ContractError::UnexpectedErrorCategory { .. } => "unexpected_error_category",
            ContractError::InvalidErrorSpan { .. } => "invalid_error_span",
            ContractError::DeepValidRejected { .. } => "deep_valid_rejected",
            ContractError::DeepValidInvalidTree { .. } => "deep_valid_invalid_tree",
            ContractError::DeepUnclosedAccepted { .. } => "deep_unclosed_accepted",
            ContractError::UnboundedStorageRetention { .. } => "unbounded_storage_retention",
            ContractError::ResilienceProbePanicked { .. } => "resilience_probe_panicked",
        };
        tags.push(tag);
    }
    assert_eq!(tags.len(), variants.len());
}
