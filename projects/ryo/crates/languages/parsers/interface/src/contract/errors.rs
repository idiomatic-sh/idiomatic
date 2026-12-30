//! Typed contract violations reported by [`super::connections::check_parser_invariants`].

use crate::tree::errors::{ParseError, TreeInvariantError};
use crate::tree::schema::NodeIndex;
use crate::tree::types::{BufferCapacity, SourceSpan};
use core::fmt::{Display, Formatter, Result as FmtResult};

/// Invariant violation discovered while verifying a [`crate::parser::interface::ParserServicePort`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractError {
    /// Contract sample suite supplied zero valid samples.
    EmptyValidSamples,
    /// Parser rejected a valid contract sample.
    ValidSampleRejected {
        /// Zero-based index inside `ParserContractSamples::valid_samples`.
        sample_index: usize,
        /// Parse error returned by the parser.
        error: ParseError,
    },
    /// Accepted flat tree failed [`crate::tree::validation::validate_flat_tree`].
    TreeInvariantFailed {
        /// Zero-based index inside `ParserContractSamples::valid_samples` (or resilience case index).
        sample_index: usize,
        /// First structural invariant violation discovered.
        error: TreeInvariantError,
    },
    /// Two consecutive parses on reused storage produced different node counts.
    NonDeterministicParse {
        /// Zero-based index inside `ParserContractSamples::valid_samples`.
        sample_index: usize,
        /// Node count emitted on the first parse.
        first_count: usize,
        /// Node count emitted on the second parse.
        second_count: usize,
    },
    /// Two consecutive parses on reused storage differed at a specific node index.
    NonDeterministicNode {
        /// Zero-based index inside `ParserContractSamples::valid_samples`.
        sample_index: usize,
        /// First preorder node index where the two parses diverged.
        node_index: NodeIndex,
    },
    /// Parser accepted an input marked malformed in `ParserContractSamples::malformed_samples`.
    MalformedSampleAccepted {
        /// Zero-based index inside `ParserContractSamples::malformed_samples`.
        sample_index: usize,
    },
    /// Parser rejected a malformed, unclosed, or resilience input with a non-syntax internal error.
    UnexpectedErrorCategory {
        /// Zero-based sample index (or nesting depth for deep-unclosed probes).
        sample_index: usize,
        /// Internal/non-syntax parse error returned instead of [`ParseError::Syntax`].
        error: ParseError,
    },
    /// Parser reported a syntax-error span that is inverted, out of bounds, or splits a UTF-8 char.
    InvalidErrorSpan {
        /// Zero-based sample index.
        sample_index: usize,
        /// Invalid diagnostic span reported by the parser.
        span: SourceSpan,
        /// Source byte length.
        source_len: usize,
    },
    /// OS refused to spawn the bounded-stack probe thread.
    StackProbeSpawnFailed,
    /// Parser panicked or overflowed the 128 KiB stack during a deep-nesting probe.
    StackProbePanicked {
        /// Nesting depth under test when the probe thread aborted.
        depth: usize,
    },
    /// Parser rejected a deep-nested valid sample on the 128 KiB probe thread.
    DeepValidRejected {
        /// Nesting depth under test.
        depth: usize,
        /// Parse error returned by the parser.
        error: ParseError,
    },
    /// Deep-nested valid sample produced a tree that failed [`crate::tree::validation::validate_flat_tree`].
    DeepValidInvalidTree {
        /// Nesting depth under test.
        depth: usize,
        /// First structural invariant violation discovered.
        error: TreeInvariantError,
    },
    /// Parser accepted an unclosed deep-nested malformed sample on the 128 KiB probe thread.
    DeepUnclosedAccepted {
        /// Nesting depth under test.
        depth: usize,
    },
    /// Storage retained more capacity than `max_retained_capacity` after `reset_storage`.
    UnboundedStorageRetention {
        /// Observed retained buffer capacity after `reset_storage`.
        retained: BufferCapacity,
        /// Maximum allowed capacity configured by the contract suite.
        max_allowed: BufferCapacity,
    },
    /// Parser panicked on a built-in empty, NUL-byte, BOM, or truncated UTF-8 resilience input.
    ResilienceProbePanicked {
        /// Zero-based index inside the built-in resilience input table.
        case_index: usize,
    },
}

impl Display for ContractError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match *self {
            Self::EmptyValidSamples => {
                f.write_str("parser contract requires at least one valid sample")
            }
            Self::ValidSampleRejected {
                sample_index,
                error,
            } => write!(f, "valid sample #{sample_index} was rejected: {error}"),
            Self::TreeInvariantFailed {
                sample_index,
                error,
            } => write!(
                f,
                "sample #{sample_index} failed flat-tree invariant check: {error}"
            ),
            Self::NonDeterministicParse {
                sample_index,
                first_count,
                second_count,
            } => write!(
                f,
                "valid sample #{sample_index} parsed non-deterministically ({first_count} vs {second_count} nodes)"
            ),
            Self::NonDeterministicNode {
                sample_index,
                node_index,
            } => write!(
                f,
                "valid sample #{sample_index} diverged at node {} on second parse",
                u32::from(node_index)
            ),
            Self::MalformedSampleAccepted { sample_index } => write!(
                f,
                "malformed sample #{sample_index} was unexpectedly accepted"
            ),
            Self::UnexpectedErrorCategory {
                sample_index,
                error,
            } => write!(
                f,
                "sample #{sample_index} failed with non-syntax error instead of ParseError::Syntax: {error}"
            ),
            Self::InvalidErrorSpan {
                sample_index,
                span,
                source_len,
            } => write!(
                f,
                "sample #{sample_index} returned invalid UTF-8 error span {}..{} for {source_len}-byte input",
                u32::from(span.start),
                u32::from(span.end)
            ),
            Self::StackProbeSpawnFailed => {
                f.write_str("failed to spawn 128 KiB stack probe thread")
            }
            Self::StackProbePanicked { depth } => write!(
                f,
                "parser panicked on 128 KiB stack probe at nesting depth {depth}"
            ),
            Self::DeepValidRejected { depth, error } => write!(
                f,
                "deep valid sample at depth {depth} was rejected: {error}"
            ),
            Self::DeepValidInvalidTree { depth, error } => write!(
                f,
                "deep valid sample at depth {depth} failed flat-tree invariant check: {error}"
            ),
            Self::DeepUnclosedAccepted { depth } => write!(
                f,
                "deep unclosed malformed sample at depth {depth} was unexpectedly accepted"
            ),
            Self::UnboundedStorageRetention {
                retained,
                max_allowed,
            } => write!(
                f,
                "storage retained capacity {} exceeds max allowed {}",
                usize::from(retained),
                usize::from(max_allowed)
            ),
            Self::ResilienceProbePanicked { case_index } => write!(
                f,
                "parser panicked on built-in resilience case #{case_index}"
            ),
        }
    }
}
