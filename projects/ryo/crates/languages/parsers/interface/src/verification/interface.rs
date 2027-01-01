//! Measured parser invariant verification service port.

use super::errors::ContractError;
use super::schema::ProbeNestingDepth;
use super::types::ParserContractSamples;
use crate::tree::types::ParserSource;

/// Contract verifying every mandatory flat-preorder parser law against a bound parser.
pub trait VerificationServicePort: Send + Sync {
    /// Verify pre-lend tree invariants, deterministic double-parse parity, syntax-error UTF-8 span
    /// validity, zero-panic resilience, deep-nesting probes, and bounded storage retention against
    /// the bound parser using `samples`.
    ///
    /// # Errors
    /// Returns the first [`ContractError`] violated by the bound parser.
    fn check_parser_invariants(
        &self,
        samples: &ParserContractSamples<'_>,
    ) -> Result<(), ContractError>;

    /// Verify one deep-nested valid `source` at `depth` parses into a valid flat tree and resets storage.
    ///
    /// # Errors
    /// Returns [`ContractError::DeepValidRejected`] or [`ContractError::DeepValidInvalidTree`].
    fn check_deep_valid(
        &self,
        depth: ProbeNestingDepth,
        source: ParserSource<'_>,
    ) -> Result<(), ContractError>;

    /// Verify one deep-nested unclosed malformed `source` at `depth` is cleanly rejected with a
    /// valid UTF-8 syntax diagnostic span.
    ///
    /// # Errors
    /// Returns [`ContractError::DeepUnclosedAccepted`], [`ContractError::UnexpectedErrorCategory`],
    /// or [`ContractError::InvalidErrorSpan`].
    fn check_deep_unclosed(
        &self,
        depth: ProbeNestingDepth,
        source: ParserSource<'_>,
    ) -> Result<(), ContractError>;
}
