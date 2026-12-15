//! Unit tests verifying display formatting for every `ParseMemoryError` variant.

use super::errors::{ParseMemoryError, ProjectContractError, RenderContractError};
use super::types::{HeapBytes, ParseMemoryMultiplier};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::connection::concepts::manifest::types::PerFileSupport;
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::{FillCompleteness, RenderSupport};
use ryo_table::table::types::Count;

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
    let project_errors = [
        ProjectContractError::PerFileSupportMismatch {
            expected: PerFileSupport::Supported,
            actual: PerFileSupport::Unsupported,
        },
        ProjectContractError::UnsupportedFileRowsDidNotRefuse,
        ProjectContractError::UnrelatedProjectFailed(ProjectError::Unsupported),
        ProjectContractError::UnrelatedProjectParsedManifest {
            refused_count: Count::from(1_usize),
        },
        ProjectContractError::UnrelatedProjectEmittedOutput,
    ];
    for err in project_errors {
        assert_ne!(err.to_string(), "");
    }
    let render_errors = [
        RenderContractError::RenderSupportMismatch {
            expected: RenderSupport::Supported,
            actual: RenderSupport::Unsupported,
        },
        RenderContractError::WalkFailed(WalkError::Library),
        RenderContractError::NonCanonicalUnsupportedOutcome,
        RenderContractError::RenderProbeFailed(WalkError::Library),
        RenderContractError::NoVisit,
    ];
    for err in render_errors {
        assert_ne!(err.to_string(), "");
    }
}
