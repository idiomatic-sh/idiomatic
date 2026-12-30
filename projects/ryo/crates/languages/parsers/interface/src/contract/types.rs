//! Pure data definitions for [`super::connections::check_parser_invariants`].

use crate::tree::types::{BufferCapacity, ParserSource};

/// Typed nesting depth used to label bounded-stack deep-nesting probes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProbeNestingDepth(usize);

impl From<usize> for ProbeNestingDepth {
    #[inline]
    fn from(depth: usize) -> Self {
        Self(depth)
    }
}

impl From<ProbeNestingDepth> for usize {
    #[inline]
    fn from(depth: ProbeNestingDepth) -> Self {
        depth.0
    }
}

/// Typed thread stack size budget in bytes for bounded-stack probe execution.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StackByteBudget(usize);

impl From<usize> for StackByteBudget {
    #[inline]
    fn from(bytes: usize) -> Self {
        Self(bytes)
    }
}

impl From<StackByteBudget> for usize {
    #[inline]
    fn from(budget: StackByteBudget) -> Self {
        budget.0
    }
}

/// Language-provided sample corpus exercised by [`super::connections::check_parser_invariants`].
#[derive(Clone, Copy, Debug)]
pub struct ParserContractSamples<'a> {
    /// Representative valid inputs (including multi-byte UTF-8) verified for invariants and determinism.
    pub valid_samples: &'a [ParserSource<'a>],
    /// Malformed or truncated inputs that must fail cleanly with valid UTF-8 diagnostic spans.
    pub malformed_samples: &'a [ParserSource<'a>],
    /// Valid input nested to at least [`super::constants::SHALLOW_NESTING_DEPTH`] (250) levels.
    pub deep_valid_250: ParserSource<'a>,
    /// Valid input nested to at least [`super::constants::DEEP_NESTING_DEPTH`] (1,000) levels.
    pub deep_valid_1000: ParserSource<'a>,
    /// Unclosed malformed input nested to at least 250 levels.
    pub deep_unclosed_250: ParserSource<'a>,
    /// Unclosed malformed input nested to at least 1,000 levels.
    pub deep_unclosed_1000: ParserSource<'a>,
    /// Large valid input used to grow worker scratch storage before testing bounded reset.
    pub huge_valid_sample: ParserSource<'a>,
    /// Small valid input parsed after `reset_storage` to prove bounded capacity retention.
    pub small_valid_sample: ParserSource<'a>,
    /// Maximum allowed [`crate::parser::interface::ParserSessionServicePort::retained_capacity`]
    /// immediately after `reset_storage`.
    pub max_retained_capacity: BufferCapacity,
}

/// Bound contract verifier pairing an immutable parser with the invariant verification methods.
#[derive(Clone, Copy, Debug)]
pub struct ContractVerifier<'a, P> {
    /// Borrowed immutable parser under test.
    pub(super) parser: &'a P,
}
