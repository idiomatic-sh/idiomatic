//! Unit tests verifying display formatting across every `ContractError` variant.

use super::errors::ContractError;
use crate::tree::errors::{InvariantError, ParseError};
use crate::tree::schema::{NodeIndex, SourceOffset};
use crate::tree::types::{BufferCapacity, SourceSpan};

#[test]
fn contract_error_variants_format_cleanly() {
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
            node_index: NodeIndex::ROOT,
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
            span: SourceSpan::empty_at(SourceOffset::ZERO),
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
    for error in variants {
        assert_ne!(error.to_string(), "");
    }
}
