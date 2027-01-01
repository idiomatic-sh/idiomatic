//! Typed contract violations reported by [`super::interface::VerificationServicePort`].

use crate::tree::errors::{InvariantError, ParseError};
use crate::tree::schema::NodeIndex;
use crate::tree::types::{BufferCapacity, SourceSpan};
use thiserror::Error;

/// Invariant violation discovered while verifying a [`crate::parser::interface::ParserServicePort`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ContractError {
    /// Contract sample suite supplied zero valid samples.
    #[error("parser contract requires at least one valid sample")]
    EmptyValidSamples,
    /// Parser rejected a valid contract sample.
    #[error("valid sample #{sample_index} was rejected: {error}")]
    ValidSampleRejected {
        /// Zero-based index inside `ParserContractSamples::valid_samples`.
        sample_index: usize,
        /// Parse error returned by the parser.
        error: ParseError,
    },
    /// Accepted flat tree failed flat-tree invariant validation.
    #[error("sample #{sample_index} failed flat-tree invariant check: {error}")]
    TreeInvariantFailed {
        /// Zero-based index inside `ParserContractSamples::valid_samples` (or resilience case index).
        sample_index: usize,
        /// First structural invariant violation discovered.
        error: InvariantError,
    },
    /// Two consecutive parses on reused storage produced different node counts.
    #[error(
        "valid sample #{sample_index} parsed non-deterministically ({first_count} vs {second_count} nodes)"
    )]
    NonDeterministicParse {
        /// Zero-based index inside `ParserContractSamples::valid_samples`.
        sample_index: usize,
        /// Node count emitted on the first parse.
        first_count: usize,
        /// Node count emitted on the second parse.
        second_count: usize,
    },
    /// Two consecutive parses on reused storage differed at a specific node index.
    #[error(
        "valid sample #{sample_index} diverged at node {} on second parse",
        u32::from(*node_index)
    )]
    NonDeterministicNode {
        /// Zero-based index inside `ParserContractSamples::valid_samples`.
        sample_index: usize,
        /// First preorder node index where the two parses diverged.
        node_index: NodeIndex,
    },
    /// Parser accepted an input marked malformed in `ParserContractSamples::malformed_samples`.
    #[error("malformed sample #{sample_index} was unexpectedly accepted")]
    MalformedSampleAccepted {
        /// Zero-based index inside `ParserContractSamples::malformed_samples`.
        sample_index: usize,
    },
    /// Parser rejected a malformed, unclosed, or resilience input with a non-syntax internal error.
    #[error(
        "sample #{sample_index} failed with non-syntax error instead of ParseError::Syntax: {error}"
    )]
    UnexpectedErrorCategory {
        /// Zero-based sample index (or nesting depth for deep-unclosed probes).
        sample_index: usize,
        /// Internal/non-syntax parse error returned instead of [`ParseError::Syntax`].
        error: ParseError,
    },
    /// Parser reported a syntax-error span that is inverted, out of bounds, or splits a UTF-8 char.
    #[error(
        "sample #{sample_index} returned invalid UTF-8 error span {}..{} for {source_len}-byte input",
        u32::from(span.start),
        u32::from(span.end)
    )]
    InvalidErrorSpan {
        /// Zero-based sample index.
        sample_index: usize,
        /// Invalid diagnostic span reported by the parser.
        span: SourceSpan,
        /// Source byte length.
        source_len: usize,
    },
    /// Parser rejected a deep-nested valid sample.
    #[error("deep valid sample at depth {depth} was rejected: {error}")]
    DeepValidRejected {
        /// Nesting depth under test.
        depth: usize,
        /// Parse error returned by the parser.
        error: ParseError,
    },
    /// Deep-nested valid sample produced a tree that failed flat-tree validation.
    #[error("deep valid sample at depth {depth} failed flat-tree invariant check: {error}")]
    DeepValidInvalidTree {
        /// Nesting depth under test.
        depth: usize,
        /// First structural invariant violation discovered.
        error: InvariantError,
    },
    /// Parser accepted an unclosed deep-nested malformed sample.
    #[error("deep unclosed malformed sample at depth {depth} was unexpectedly accepted")]
    DeepUnclosedAccepted {
        /// Nesting depth under test.
        depth: usize,
    },
    /// Storage retained more capacity than `max_retained_capacity` after `reset_storage`.
    #[error(
        "storage retained capacity {} exceeds max allowed {}",
        usize::from(*retained),
        usize::from(*max_allowed)
    )]
    UnboundedStorageRetention {
        /// Observed retained buffer capacity after `reset_storage`.
        retained: BufferCapacity,
        /// Maximum allowed capacity configured by the contract suite.
        max_allowed: BufferCapacity,
    },
    /// Parser panicked on a built-in empty, NUL-byte, BOM, or truncated UTF-8 resilience input.
    #[error("parser panicked on built-in resilience case #{case_index}")]
    ResilienceProbePanicked {
        /// Zero-based index inside the built-in resilience input table.
        case_index: usize,
    },
}
