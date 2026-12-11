//! Failure diagnostics for the uniform parse-memory multiplier contract.

use super::types::{HeapBytes, ParseMemoryMultiplier};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::connection::errors::WalkError;
use crate::connection::types::FillCompleteness;
use ryo_table::Count;

/// Why a language adapter failed the uniform parse-memory multiplier contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ParseMemoryError {
    /// Sample was smaller than the minimum realistic file size required by the contract.
    #[error("parse-memory sample too small: {} bytes < minimum {} bytes", usize::from(*.source_bytes), usize::from(*.min_bytes))]
    SampleTooSmall {
        /// Actual sample length in bytes.
        source_bytes: Count,
        /// Minimum required length in bytes.
        min_bytes: Count,
    },
    /// Syntax-only walk failed before completing.
    #[error("syntax-only walk failed: {0}")]
    WalkFailed(#[from] WalkError),
    /// Generated sample parsed with incomplete syntax rather than a clean syntax tree.
    #[error("expected SyntaxCompleteness::Complete, got {0:?}")]
    IncompleteSyntax(SyntaxCompleteness),
    /// Language violated lazy `fills_are_complete()` on a clean syntax-only walk.
    #[error("expected FillCompleteness::Complete on syntax-only walk, got {0:?}")]
    IncompleteFills(FillCompleteness),
    /// Syntax walk emitted zero elements into `FileTree`.
    #[error("syntax-only walk produced zero FileTree elements")]
    EmptyTree,
    /// Peak live heap bytes during syntax-only parse exceeded `max_multiplier * source_bytes`.
    #[error(
        "parse peak heap {peak_heap_bytes} exceeded {max_multiplier} ceiling ({budget_bytes}) for {} source bytes",
        usize::from(*.source_bytes)
    )]
    MultiplierExceeded {
        /// Input source length in bytes.
        source_bytes: Count,
        /// Observed peak live heap bytes.
        peak_heap_bytes: HeapBytes,
        /// Configured ceiling multiplier.
        max_multiplier: ParseMemoryMultiplier,
        /// Maximum permitted peak heap bytes (`source_bytes * max_multiplier`).
        budget_bytes: HeapBytes,
    },
}
