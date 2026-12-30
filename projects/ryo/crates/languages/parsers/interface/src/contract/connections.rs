//! Thread-stack boundary and wiring entry point for parser contract verification.

use super::errors::ContractError;
use super::types::{ContractVerifier, ParserContractSamples, ProbeNestingDepth, StackByteBudget};
use crate::parser::interface::ParserServicePort;
use std::thread::{self, Builder};

/// Execute `probe` on a dedicated scoped thread whose call stack is capped at `budget` bytes.
///
/// # Errors
/// Returns [`ContractError::StackProbeSpawnFailed`] if the OS rejects thread creation,
/// [`ContractError::StackProbePanicked`] if `probe` panics, or propagates `probe`'s error.
pub fn run_on_bounded_stack<F>(
    budget: StackByteBudget,
    depth: ProbeNestingDepth,
    probe: F,
) -> Result<(), ContractError>
where
    F: FnOnce() -> Result<(), ContractError> + Send,
{
    thread::scope(|scope| {
        let Ok(handle) = Builder::new()
            .stack_size(usize::from(budget))
            .spawn_scoped(scope, probe)
        else {
            return Err(ContractError::StackProbeSpawnFailed);
        };
        match handle.join() {
            Ok(outcome) => outcome,
            Err(_) => Err(ContractError::StackProbePanicked {
                depth: usize::from(depth),
            }),
        }
    })
}

/// Verify every mandatory flat-preorder parser law against `parser` using `samples`:
/// 1. Pre-lend [`crate::tree::validation::validate_flat_tree`] verification on every accepted sample.
/// 2. Bit-for-bit deterministic double-parse parity across reused storage.
/// 3. Clean [`crate::tree::errors::ParseError::Syntax`] rejection with valid UTF-8 diagnostic
///    spans on malformed and deep-unclosed samples (rejecting internal builder/invariant errors).
/// 4. Zero-panic resilience on empty, NUL-byte, BOM, and truncated multi-byte UTF-8 inputs
///    (requiring valid trees on acceptance or [`crate::tree::errors::ParseError::Syntax`] on rejection).
/// 5. 128 KiB thread-stack deep-nesting probes at depths 250 and 1,000 for valid and unclosed inputs.
/// 6. Bounded worker storage retention across huge-to-small input reuse.
///
/// # Errors
/// Returns the first [`ContractError`] violated by `parser`.
pub fn check_parser_invariants<P>(
    parser: &P,
    samples: &ParserContractSamples<'_>,
) -> Result<(), ContractError>
where
    P: ParserServicePort + Sync,
{
    ContractVerifier::new(parser).verify(samples)
}
