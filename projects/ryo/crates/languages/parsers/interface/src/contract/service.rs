//! Bound parser contract verification service enforcing every mandatory parser invariant.

use super::connections;
use super::constants::{
    DEEP_NESTING_DEPTH, RESILIENCE_INPUTS, SHALLOW_NESTING_DEPTH, STACK_PROBE_BYTES,
};
use super::errors::ContractError;
use super::types::{ContractVerifier, ParserContractSamples, ProbeNestingDepth, StackByteBudget};
use crate::parser::interface::{ParserServicePort, ParserSessionServicePort as _};
use crate::tree::constants as tree_constants;
use crate::tree::errors::ParseError;
use crate::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NodeIndex, SourceOffset};
use crate::tree::types::{FlatNode, NodeCount, ParserSource, SourceSpan};
use crate::tree::validation;
use std::panic::{self, AssertUnwindSafe};

/// Require that `error` is [`ParseError::Syntax`] and that its span is in-bounds and UTF-8 aligned.
fn validate_syntax_error(
    sample_index: NodeCount,
    error: ParseError,
    source: ParserSource<'_>,
) -> Result<(), ContractError> {
    let raw_index = usize::from(sample_index);
    let ParseError::Syntax { start, end, .. } = error else {
        return Err(ContractError::UnexpectedErrorCategory {
            sample_index: raw_index,
            error,
        });
    };
    let span = SourceSpan::new(SourceOffset::from(start), SourceOffset::from(end));
    let text = source.as_ref();
    let source_len = text.len();
    let Ok(start_pos) = tree_constants::offset_to_usize(span.start) else {
        return Err(ContractError::InvalidErrorSpan {
            sample_index: raw_index,
            span,
            source_len,
        });
    };
    let Ok(end_pos) = tree_constants::offset_to_usize(span.end) else {
        return Err(ContractError::InvalidErrorSpan {
            sample_index: raw_index,
            span,
            source_len,
        });
    };
    if start_pos > end_pos
        || end_pos > source_len
        || !text.is_char_boundary(start_pos)
        || !text.is_char_boundary(end_pos)
    {
        return Err(ContractError::InvalidErrorSpan {
            sample_index: raw_index,
            span,
            source_len,
        });
    }
    Ok(())
}

/// Find the first differing node index between two same-length slices outside any outer loop.
fn locate_first_diff<K, F>(
    sample_index: NodeCount,
    first: &[FlatNode<K, F>],
    second: &[FlatNode<K, F>],
) -> ContractError
where
    K: Copy + Eq,
    F: Copy + Eq,
{
    let raw_index = usize::from(sample_index);
    for (pos, (&left, &right)) in first.iter().zip(second.iter()).enumerate() {
        if left != right {
            let node_index = match NodeIndex::try_from(pos) {
                Ok(idx) => idx,
                Err(_) => NodeIndex::ROOT,
            };
            return ContractError::NonDeterministicNode {
                sample_index: raw_index,
                node_index,
            };
        }
    }
    ContractError::NonDeterministicNode {
        sample_index: raw_index,
        node_index: NodeIndex::ROOT,
    }
}

impl<'a, P> ContractVerifier<'a, P> {
    /// Bind a contract verifier to an immutable `parser`.
    #[must_use = "returns the bound parser contract verifier"]
    #[inline]
    pub const fn new(parser: &'a P) -> Self {
        Self { parser }
    }
}

impl<P> ContractVerifier<'_, P>
where
    P: ParserServicePort + Sync,
{
    /// Run the full parser contract verification suite against `samples`.
    ///
    /// # Errors
    /// Returns the first [`ContractError`] violated by the bound parser.
    pub fn verify(&self, samples: &ParserContractSamples<'_>) -> Result<(), ContractError> {
        self.verify_valid_and_deterministic(samples)?;
        self.verify_malformed_samples(samples)?;
        self.verify_resilience()?;
        self.probe_deep_valid(
            samples.deep_valid_250,
            ProbeNestingDepth::from(SHALLOW_NESTING_DEPTH),
        )?;
        self.probe_deep_valid(
            samples.deep_valid_1000,
            ProbeNestingDepth::from(DEEP_NESTING_DEPTH),
        )?;
        self.probe_deep_unclosed(
            samples.deep_unclosed_250,
            ProbeNestingDepth::from(SHALLOW_NESTING_DEPTH),
        )?;
        self.probe_deep_unclosed(
            samples.deep_unclosed_1000,
            ProbeNestingDepth::from(DEEP_NESTING_DEPTH),
        )?;
        self.verify_bounded_storage_reuse(samples)
    }

    /// Verify pre-lend `validate_flat_tree` invariants and deterministic double-parse parity across valid samples.
    fn verify_valid_and_deterministic(
        &self,
        samples: &ParserContractSamples<'_>,
    ) -> Result<(), ContractError> {
        if samples.valid_samples.is_empty() {
            return Err(ContractError::EmptyValidSamples);
        }
        let mut storage = self.parser.storage();
        let mut snapshot: Vec<FlatNode<P::Kind, P::Field>> =
            Vec::with_capacity(DEFAULT_WALK_STACK_CAPACITY);

        for (sample_index, &source) in samples.valid_samples.iter().enumerate() {
            {
                let mut session = P::Session::from((self.parser, &mut storage));
                session.reset_storage();
                let first_parsed = match session.parse(source) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        return Err(ContractError::ValidSampleRejected {
                            sample_index,
                            error,
                        });
                    }
                };
                if let Err(error) = validation::validate_flat_tree(first_parsed.tree, source) {
                    return Err(ContractError::TreeInvariantFailed {
                        sample_index,
                        error,
                    });
                }
                snapshot.clear();
                snapshot.extend_from_slice(first_parsed.tree.as_slice());
            }

            let mut session = P::Session::from((self.parser, &mut storage));
            session.reset_storage();
            let second_parsed = match session.parse(source) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(ContractError::ValidSampleRejected {
                        sample_index,
                        error,
                    });
                }
            };
            if let Err(error) = validation::validate_flat_tree(second_parsed.tree, source) {
                return Err(ContractError::TreeInvariantFailed {
                    sample_index,
                    error,
                });
            }
            let second_slice = second_parsed.tree.as_slice();
            if snapshot.len() != second_slice.len() {
                return Err(ContractError::NonDeterministicParse {
                    sample_index,
                    first_count: snapshot.len(),
                    second_count: second_slice.len(),
                });
            }
            if snapshot.as_slice() != second_slice {
                return Err(locate_first_diff(
                    NodeCount::from(sample_index),
                    snapshot.as_slice(),
                    second_slice,
                ));
            }
        }
        Ok(())
    }

    /// Verify that every malformed sample is cleanly rejected with [`ParseError::Syntax`] and valid UTF-8 spans.
    fn verify_malformed_samples(
        &self,
        samples: &ParserContractSamples<'_>,
    ) -> Result<(), ContractError> {
        let mut storage = self.parser.storage();
        for (sample_index, &source) in samples.malformed_samples.iter().enumerate() {
            let mut session = P::Session::from((self.parser, &mut storage));
            session.reset_storage();
            match session.parse(source) {
                Ok(_) => return Err(ContractError::MalformedSampleAccepted { sample_index }),
                Err(error) => validate_syntax_error(NodeCount::from(sample_index), error, source)?,
            }
        }
        Ok(())
    }

    /// Verify that empty, NUL-byte, BOM, and truncated UTF-8 inputs never panic and preserve span/tree invariants.
    fn verify_resilience(&self) -> Result<(), ContractError> {
        let mut storage = self.parser.storage();
        for (case_index, &raw) in RESILIENCE_INPUTS.iter().enumerate() {
            let source = ParserSource::from(raw);
            let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                let mut session = P::Session::from((self.parser, &mut storage));
                session.reset_storage();
                match session.parse(source) {
                    Ok(parsed) => match validation::validate_flat_tree(parsed.tree, source) {
                        Ok(()) => Ok(()),
                        Err(error) => Err(ContractError::TreeInvariantFailed {
                            sample_index: case_index,
                            error,
                        }),
                    },
                    Err(error) => validate_syntax_error(NodeCount::from(case_index), error, source),
                }
            }));
            match outcome {
                Ok(inner) => inner?,
                Err(_) => return Err(ContractError::ResilienceProbePanicked { case_index }),
            }
        }
        Ok(())
    }

    /// Run one 128 KiB bounded-stack probe expecting a valid flat tree at `depth`.
    fn probe_deep_valid(
        &self,
        source: ParserSource<'_>,
        depth: ProbeNestingDepth,
    ) -> Result<(), ContractError> {
        let budget = StackByteBudget::from(STACK_PROBE_BYTES);
        connections::run_on_bounded_stack(budget, depth, || {
            let mut storage = self.parser.storage();
            {
                let mut session = P::Session::from((self.parser, &mut storage));
                let parsed = match session.parse(source) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        return Err(ContractError::DeepValidRejected {
                            depth: usize::from(depth),
                            error,
                        });
                    }
                };
                if let Err(error) = validation::validate_flat_tree(parsed.tree, source) {
                    return Err(ContractError::DeepValidInvalidTree {
                        depth: usize::from(depth),
                        error,
                    });
                }
            }
            P::Session::from((self.parser, &mut storage)).reset_storage();
            Ok(())
        })
    }

    /// Run one 128 KiB bounded-stack probe expecting clean rejection of an unclosed malformed input at `depth`.
    fn probe_deep_unclosed(
        &self,
        source: ParserSource<'_>,
        depth: ProbeNestingDepth,
    ) -> Result<(), ContractError> {
        let budget = StackByteBudget::from(STACK_PROBE_BYTES);
        connections::run_on_bounded_stack(budget, depth, || {
            let mut storage = self.parser.storage();
            {
                let mut session = P::Session::from((self.parser, &mut storage));
                match session.parse(source) {
                    Ok(_) => {
                        return Err(ContractError::DeepUnclosedAccepted {
                            depth: usize::from(depth),
                        });
                    }
                    Err(error) => {
                        validate_syntax_error(NodeCount::from(usize::from(depth)), error, source)?;
                    }
                }
            }
            P::Session::from((self.parser, &mut storage)).reset_storage();
            Ok(())
        })
    }

    /// Verify bounded storage reuse: parsing a large input followed by reset and a small input caps retention.
    fn verify_bounded_storage_reuse(
        &self,
        samples: &ParserContractSamples<'_>,
    ) -> Result<(), ContractError> {
        let mut storage = self.parser.storage();
        {
            let mut session = P::Session::from((self.parser, &mut storage));
            let huge = match session.parse(samples.huge_valid_sample) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(ContractError::ValidSampleRejected {
                        sample_index: 0_usize,
                        error,
                    });
                }
            };
            if let Err(error) = validation::validate_flat_tree(huge.tree, samples.huge_valid_sample)
            {
                return Err(ContractError::TreeInvariantFailed {
                    sample_index: 0_usize,
                    error,
                });
            }
        }
        let retained_after_huge = {
            let mut session = P::Session::from((self.parser, &mut storage));
            session.reset_storage();
            session.retained_capacity()
        };
        if retained_after_huge > samples.max_retained_capacity {
            return Err(ContractError::UnboundedStorageRetention {
                retained: retained_after_huge,
                max_allowed: samples.max_retained_capacity,
            });
        }

        {
            let mut session = P::Session::from((self.parser, &mut storage));
            let small = match session.parse(samples.small_valid_sample) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(ContractError::ValidSampleRejected {
                        sample_index: 1_usize,
                        error,
                    });
                }
            };
            if let Err(error) =
                validation::validate_flat_tree(small.tree, samples.small_valid_sample)
            {
                return Err(ContractError::TreeInvariantFailed {
                    sample_index: 1_usize,
                    error,
                });
            }
        }
        let retained_after_small = {
            let mut session = P::Session::from((self.parser, &mut storage));
            session.reset_storage();
            session.retained_capacity()
        };
        if retained_after_small > samples.max_retained_capacity {
            return Err(ContractError::UnboundedStorageRetention {
                retained: retained_after_small,
                max_allowed: samples.max_retained_capacity,
            });
        }
        Ok(())
    }
}
