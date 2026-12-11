//! Unit tests verifying display formatting for every `ParseMemoryError` variant.

use super::errors::ParseMemoryError;
use super::types::{HeapBytes, ParseMemoryMultiplier};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::connection::errors::WalkError;
use crate::connection::types::FillCompleteness;
use ryo_table::Count;

#[test]
fn every_parse_memory_error_variant_formats_clearly() {
    let cases = [
        ParseMemoryError::SampleTooSmall {
            source_bytes: Count::from(10_usize),
            min_bytes: Count::from(150_000_usize),
        },
        ParseMemoryError::WalkFailed(WalkError::Unsupported),
        ParseMemoryError::IncompleteSyntax(SyntaxCompleteness::Incomplete),
        ParseMemoryError::IncompleteFills(FillCompleteness::Incomplete),
        ParseMemoryError::EmptyTree,
        ParseMemoryError::MultiplierExceeded {
            source_bytes: Count::from(200_000_usize),
            peak_heap_bytes: HeapBytes::from(10_000_000_usize),
            max_multiplier: ParseMemoryMultiplier::from(25_u32),
            budget_bytes: HeapBytes::from(5_000_000_usize),
        },
    ];
    for err in cases {
        let rendered = err.to_string();
        assert!(
            !rendered.is_empty(),
            "error display must be non-empty for {err:?}"
        );
    }
}
