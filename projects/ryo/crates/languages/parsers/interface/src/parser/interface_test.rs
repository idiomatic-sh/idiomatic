//! Shared parser contract verifier (`feature = "testing"`) and stateless parser unit proofs.

use super::interface::ParserServicePort;
#[cfg(test)]
use super::interface::ParserSessionServicePort;
#[cfg(not(test))]
use super::interface::ParserSessionServicePort as _;
use super::types::SessionContext;
#[cfg(test)]
use crate::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use crate::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use crate::tree::errors::ParseError;
#[cfg(test)]
use crate::tree::errors::SiblingPosition;
#[cfg(test)]
use crate::tree::schema::SOURCE_OFFSET_ZERO;
use crate::tree::schema::{DEFAULT_WALK_STACK_CAPACITY, NODE_INDEX_ROOT, NodeIndex, SourceOffset};
#[cfg(test)]
use crate::tree::types::{BufferCapacity, FlatNodeParts, FlatTree, ParsedTree};
use crate::tree::types::{FlatNode, NodeCount, ParserSource, SourceSpan};
use crate::tree::types_test;
use crate::verification::errors::ContractError;
use crate::verification::schema::{DEEP_NESTING_DEPTH, ProbeNestingDepth, SHALLOW_NESTING_DEPTH};
use crate::verification::types::ParserContractSamples;
use std::panic::{self, AssertUnwindSafe};

/// Built-in edge-case inputs checked for zero-panic resilience and valid UTF-8 error spans.
const RESILIENCE_INPUTS: [&str; 5] =
    ["", "\0", "\0\0\0", "\"unclosed\0utf8\u{1F680}", "\u{FEFF}"];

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
    let span = SourceSpan {
        start: SourceOffset::from(start),
        end: SourceOffset::from(end),
    };
    let text = source.as_ref();
    let source_len = text.len();
    let Ok(start_pos) = usize::try_from(u32::from(span.start)) else {
        return Err(ContractError::InvalidErrorSpan {
            sample_index: raw_index,
            span,
            source_len,
        });
    };
    let Ok(end_pos) = usize::try_from(u32::from(span.end)) else {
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
            let node_index = NodeIndex::try_from(pos).unwrap_or(NODE_INDEX_ROOT);
            return ContractError::NonDeterministicNode {
                sample_index: raw_index,
                node_index,
            };
        }
    }
    ContractError::NonDeterministicNode {
        sample_index: raw_index,
        node_index: NODE_INDEX_ROOT,
    }
}

/// Verify pre-lend validation invariants and deterministic double-parse parity across valid samples.
fn verify_valid_and_deterministic<P>(
    parser: &P,
    samples: &ParserContractSamples<'_>,
) -> Result<(), ContractError>
where
    P: ParserServicePort + Send + Sync,
{
    if samples.valid_samples.is_empty() {
        return Err(ContractError::EmptyValidSamples);
    }
    let mut storage = parser.storage();
    let mut snapshot: Vec<FlatNode<P::Kind, P::Field>> =
        Vec::with_capacity(DEFAULT_WALK_STACK_CAPACITY);

    for (sample_index, &source) in samples.valid_samples.iter().enumerate() {
        {
            let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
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
            if let Err(error) = types_test::validate_flat_tree(first_parsed.tree, source) {
                return Err(ContractError::TreeInvariantFailed {
                    sample_index,
                    error,
                });
            }
            snapshot.clear();
            snapshot.extend_from_slice(first_parsed.tree.nodes);
        }

        let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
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
        if let Err(error) = types_test::validate_flat_tree(second_parsed.tree, source) {
            return Err(ContractError::TreeInvariantFailed {
                sample_index,
                error,
            });
        }
        let second_slice = second_parsed.tree.nodes;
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
fn verify_malformed_samples<P>(
    parser: &P,
    samples: &ParserContractSamples<'_>,
) -> Result<(), ContractError>
where
    P: ParserServicePort + Send + Sync,
{
    let mut storage = parser.storage();
    for (sample_index, &source) in samples.malformed_samples.iter().enumerate() {
        let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
        session.reset_storage();
        match session.parse(source) {
            Ok(parsed) => {
                let _ = parsed.tree.nodes.len();
                return Err(ContractError::MalformedSampleAccepted { sample_index });
            }
            Err(error) => validate_syntax_error(NodeCount::from(sample_index), error, source)?,
        }
    }
    Ok(())
}

/// Verify that empty, NUL-byte, BOM, and truncated UTF-8 inputs never panic and preserve invariants.
fn verify_resilience<P>(parser: &P) -> Result<(), ContractError>
where
    P: ParserServicePort + Send + Sync,
{
    let mut storage = parser.storage();
    for (case_index, &raw) in RESILIENCE_INPUTS.iter().enumerate() {
        let source = ParserSource::from(raw);
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
            session.reset_storage();
            match session.parse(source) {
                Ok(parsed) => match types_test::validate_flat_tree(parsed.tree, source) {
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
            Err(payload) => {
                drop(payload);
                return Err(ContractError::ResilienceProbePanicked { case_index });
            }
        }
    }
    Ok(())
}

/// Verify one deep-nested valid input at `depth` parses into a valid flat tree and resets storage.
fn verify_deep_valid<P>(
    parser: &P,
    depth: ProbeNestingDepth,
    source: ParserSource<'_>,
) -> Result<(), ContractError>
where
    P: ParserServicePort + Send + Sync,
{
    let mut storage = parser.storage();
    {
        let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
        let parsed = match session.parse(source) {
            Ok(parsed) => parsed,
            Err(error) => {
                return Err(ContractError::DeepValidRejected {
                    depth: usize::from(depth),
                    error,
                });
            }
        };
        if let Err(error) = types_test::validate_flat_tree(parsed.tree, source) {
            return Err(ContractError::DeepValidInvalidTree {
                depth: usize::from(depth),
                error,
            });
        }
    }
    P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        )).reset_storage();
    Ok(())
}

/// Verify one deep-nested unclosed input at `depth` is cleanly rejected with a valid UTF-8 span.
fn verify_deep_unclosed<P>(
    parser: &P,
    depth: ProbeNestingDepth,
    source: ParserSource<'_>,
) -> Result<(), ContractError>
where
    P: ParserServicePort + Send + Sync,
{
    let mut storage = parser.storage();
    {
        let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
        match session.parse(source) {
            Ok(parsed) => {
                let _ = parsed.tree.nodes.len();
                return Err(ContractError::DeepUnclosedAccepted {
                    depth: usize::from(depth),
                });
            }
            Err(error) => {
                validate_syntax_error(NodeCount::from(usize::from(depth)), error, source)?;
            }
        }
    }
    P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        )).reset_storage();
    Ok(())
}

/// Verify bounded storage reuse: parsing a large input followed by reset and a small input caps retention.
fn verify_bounded_storage_reuse<P>(
    parser: &P,
    samples: &ParserContractSamples<'_>,
) -> Result<(), ContractError>
where
    P: ParserServicePort + Send + Sync,
{
    let mut storage = parser.storage();
    {
        let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
        let huge = match session.parse(samples.huge_valid_sample) {
            Ok(parsed) => parsed,
            Err(error) => {
                return Err(ContractError::ValidSampleRejected {
                    sample_index: 0_usize,
                    error,
                });
            }
        };
        if let Err(error) = types_test::validate_flat_tree(huge.tree, samples.huge_valid_sample) {
            return Err(ContractError::TreeInvariantFailed {
                sample_index: 0_usize,
                error,
            });
        }
    }
    let retained_after_huge = {
        let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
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
        let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
        let small = match session.parse(samples.small_valid_sample) {
            Ok(parsed) => parsed,
            Err(error) => {
                return Err(ContractError::ValidSampleRejected {
                    sample_index: 1_usize,
                    error,
                });
            }
        };
        if let Err(error) = types_test::validate_flat_tree(small.tree, samples.small_valid_sample) {
            return Err(ContractError::TreeInvariantFailed {
                sample_index: 1_usize,
                error,
            });
        }
    }
    let retained_after_small = {
        let mut session = P::Session::from((
            parser,
            SessionContext {
                storage: &mut storage,
                validator: &ReferenceFlatTreeValidator,
            },
        ));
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

/// Run the full shared parser contract proof suite against `parser` and `samples`.
///
/// # Errors
/// Returns the first [`ContractError`] violated by `parser`.
pub fn check_parser_invariants<P>(
    parser: &P,
    samples: &ParserContractSamples<'_>,
) -> Result<(), ContractError>
where
    P: ParserServicePort + Send + Sync,
{
    verify_valid_and_deterministic(parser, samples)?;
    verify_malformed_samples(parser, samples)?;
    verify_resilience(parser)?;
    verify_deep_valid(
        parser,
        ProbeNestingDepth::from(SHALLOW_NESTING_DEPTH),
        samples.deep_valid_250,
    )?;
    verify_deep_valid(
        parser,
        ProbeNestingDepth::from(DEEP_NESTING_DEPTH),
        samples.deep_valid_1000,
    )?;
    verify_deep_unclosed(
        parser,
        ProbeNestingDepth::from(SHALLOW_NESTING_DEPTH),
        samples.deep_unclosed_250,
    )?;
    verify_deep_unclosed(
        parser,
        ProbeNestingDepth::from(DEEP_NESTING_DEPTH),
        samples.deep_unclosed_1000,
    )?;
    verify_bounded_storage_reuse(parser, samples)
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ToyKind {
    Doc,
    Atom,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ToyField {
    None,
}

#[cfg(test)]
struct ToyStorage {
    nodes: Vec<FlatNode<ToyKind, ToyField>>,
}

#[cfg(test)]
struct ToyParser;

#[cfg(test)]
struct ToySession<'a, V> {
    storage: &'a mut ToyStorage,
    validator: &'a V,
}

#[cfg(test)]
impl<'a, V> From<(&'a ToyParser, SessionContext<'a, ToyStorage, V>)> for ToySession<'a, V> {
    fn from((_parser, context): (&'a ToyParser, SessionContext<'a, ToyStorage, V>)) -> Self {
        Self {
            storage: context.storage,
            validator: context.validator,
        }
    }
}

#[cfg(test)]
impl<V: FlatTreeValidatorServicePort> ParserSessionServicePort<ToyKind, ToyField, ()>
    for ToySession<'_, V>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, ToyKind, ToyField, ()>, ParseError> {
        self.reset_storage();
        let text = source.as_ref();
        if text.contains('!') || text.starts_with("(((") {
            return Err(ParseError::Syntax {
                start: 0_u32,
                end: u32::try_from(text.len().min(1_usize)).unwrap_or(0_u32),
                message: "invalid toy syntax",
            });
        }
        let end = SourceOffset::try_from(text.len())?;
        let count = if text.is_empty() { 1_usize } else { 2_usize };
        let total = NodeIndex::try_from(count)?;
        self.storage.nodes.push(FlatNode::from(FlatNodeParts {
            kind: ToyKind::Doc,
            field: ToyField::None,
            span: SourceSpan {
                start: SOURCE_OFFSET_ZERO,
                end,
            },
            subtree_end: total,
            sibling_position: SiblingPosition::Only,
        }));
        if !text.is_empty() {
            self.storage.nodes.push(FlatNode::from(FlatNodeParts {
                kind: ToyKind::Atom,
                field: ToyField::None,
                span: SourceSpan {
                    start: SOURCE_OFFSET_ZERO,
                    end,
                },
                subtree_end: total,
                sibling_position: SiblingPosition::Only,
            }));
        }
        let tree = FlatTree::from(self.storage.nodes.as_slice());
        self.validator.validate_flat_tree(tree, source)?;
        Ok(ParsedTree { tree, extra: () })
    }

    fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.storage.nodes.capacity())
    }

    fn reset_storage(&mut self) {
        self.storage.nodes.clear();
        if self.storage.nodes.capacity() > 64_usize {
            self.storage.nodes.shrink_to(64_usize);
        }
    }
}

#[cfg(test)]
impl ParserServicePort for ToyParser {
    type Kind = ToyKind;
    type Field = ToyField;
    type Storage = ToyStorage;
    type Extra = ();
    type Session<'a, V: FlatTreeValidatorServicePort + 'a> = ToySession<'a, V>;

    fn storage(&self) -> Self::Storage {
        ToyStorage {
            nodes: Vec::with_capacity(8_usize),
        }
    }
}

#[test]
fn stateless_parser_contract_and_reuse_succeed() {
    let valid = [ParserSource::from("ok"), ParserSource::from("")];
    let malformed = [ParserSource::from("!")];
    let samples = ParserContractSamples {
        valid_samples: &valid,
        malformed_samples: &malformed,
        deep_valid_250: ParserSource::from("ok"),
        deep_valid_1000: ParserSource::from("ok"),
        deep_unclosed_250: ParserSource::from("((("),
        deep_unclosed_1000: ParserSource::from("((("),
        huge_valid_sample: ParserSource::from("ok"),
        small_valid_sample: ParserSource::from("ok"),
        max_retained_capacity: BufferCapacity::from(64_usize),
    };
    assert_eq!(check_parser_invariants(&ToyParser, &samples), Ok(()));

    let mut storage = ToyParser.storage();
    let mut session = ToySession::from((
        &ToyParser,
        SessionContext {
            storage: &mut storage,
            validator: &ReferenceFlatTreeValidator,
        },
    ));
    let parsed = session.parse(ParserSource::from("hi")).expect("parse");
    assert_eq!(
        NodeCount::from(parsed.tree.nodes.len()),
        NodeCount::from(2_usize)
    );
}
