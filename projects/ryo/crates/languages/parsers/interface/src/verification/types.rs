//! Pure data definitions for [`super::interface::VerificationServicePort`].

use crate::tree::types::{BufferCapacity, ParserSource};

/// Language-provided sample corpus exercised by [`super::interface::VerificationServicePort::check_parser_invariants`].
#[derive(Clone, Copy, Debug)]
pub struct ParserContractSamples<'a> {
    /// Representative valid inputs (including multi-byte UTF-8) verified for invariants and determinism.
    pub valid_samples: &'a [ParserSource<'a>],
    /// Malformed or truncated inputs that must fail cleanly with valid UTF-8 diagnostic spans.
    pub malformed_samples: &'a [ParserSource<'a>],
    /// Valid input nested to at least [`super::schema::SHALLOW_NESTING_DEPTH`] (250) levels.
    pub deep_valid_250: ParserSource<'a>,
    /// Valid input nested to at least [`super::schema::DEEP_NESTING_DEPTH`] (1,000) levels.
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
