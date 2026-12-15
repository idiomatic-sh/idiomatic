//! Failure diagnostics for the uniform parse-memory multiplier contract.

use super::types::{HeapBytes, ParseMemoryMultiplier};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::connection::concepts::manifest::types::PerFileSupport;
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::{FillCompleteness, RenderSupport};
use ryo_table::table::types::Count;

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

/// Why a language adapter failed the Shield C high-water scratch shrink contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ScratchShrinkError {
    /// Large sample was smaller than the minimum realistic file size required by the contract.
    #[error("scratch-shrink large sample too small: {} bytes < minimum {} bytes", usize::from(*.source_bytes), usize::from(*.min_bytes))]
    SampleTooSmall {
        /// Actual large sample length in bytes.
        source_bytes: Count,
        /// Minimum required length in bytes.
        min_bytes: Count,
    },
    /// Tiny sample was empty.
    #[error("scratch-shrink tiny sample must be non-empty")]
    EmptyTinySample,
    /// Walk failed during warm-up, large, or tiny phase.
    #[error("scratch-shrink walk failed: {0}")]
    WalkFailed(#[from] WalkError),
    /// Walk emitted zero elements into `FileTree`.
    #[error("scratch-shrink walk produced zero FileTree elements")]
    EmptyTree,
    /// Reader retained more live heap bytes than permitted after walking a large file.
    #[error(
        "reader retained {retained_bytes} after {} byte file (after_large={retained_after_large}, after_tiny={retained_after_tiny}) > ceiling {max_retained_bytes}",
        usize::from(*.large_source_bytes)
    )]
    RetainedExceeded {
        /// Large input source length in bytes.
        large_source_bytes: Count,
        /// Live heap delta retained immediately after the large file.
        retained_after_large: HeapBytes,
        /// Live heap delta retained after the subsequent tiny file.
        retained_after_tiny: HeapBytes,
        /// Maximum permitted retained live heap delta.
        max_retained_bytes: HeapBytes,
        /// The offending retained byte observation.
        retained_bytes: HeapBytes,
    },
}

/// Why a language adapter failed the C2 uniform `LanguageNaming` routing contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NamingContractError {
    /// Adapter did not recognize its own sample path.
    #[error("expected recognizes(recognized_path) == Reads, got Declines")]
    RecognizedPathDeclined,
    /// Adapter erroneously recognized the foreign/unrecognized path.
    #[error("expected recognizes(unrecognized_path) == Declines, got Reads")]
    UnrecognizedPathAccepted,
    /// Walking the recognized path under `LanguageNaming::Detected` failed.
    #[error("walk of recognized path under Detected failed: {0}")]
    DetectedRecognizedFailed(WalkError),
    /// Walking the recognized path under `LanguageNaming::Named` failed.
    #[error("walk of recognized path under Named failed: {0}")]
    NamedRecognizedFailed(WalkError),
    /// Walking the recognized path produced different element counts or completeness under `Detected` vs `Named`.
    #[error(
        "Detected vs Named diverged on recognized path: detected_elements={} named_elements={}",
        usize::from(*.detected_elements),
        usize::from(*.named_elements)
    )]
    DetectedVsNamedDiverged {
        /// Element count observed under `LanguageNaming::Detected`.
        detected_elements: Count,
        /// Element count observed under `LanguageNaming::Named`.
        named_elements: Count,
    },
    /// A mismatched worker prevented the unrecognized path check.
    #[error("walk of unrecognized path under Detected failed: {0}")]
    DetectedUnrecognizedFailed(WalkError),
    /// Walking an unrecognized path under `LanguageNaming::Detected` did not return `WalkError::Unsupported`.
    #[error("expected WalkError::Unsupported for unrecognized path under Detected")]
    DetectedUnrecognizedNotRefused,
    /// Walking an unrecognized path under `LanguageNaming::Named` failed.
    #[error("walk of unrecognized path under Named failed: {0}")]
    NamedUnrecognizedFailed(WalkError),
    /// Walk produced an empty `FileTree`.
    #[error("naming contract walk produced zero FileTree elements")]
    EmptyTree,
}

/// Why a language adapter failed the uniform H1/H2 project contract (`wanted` gate + `per_file_support`).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProjectContractError {
    /// Declared `per_file_support()` did not match expected capability.
    #[error("expected per_file_support() == {expected:?}, got {actual:?}")]
    PerFileSupportMismatch {
        /// Expected per-file project capability.
        expected: PerFileSupport,
        /// Actual per-file project capability reported by the adapter.
        actual: PerFileSupport,
    },
    /// Non-per-file language did not return `ProjectError::Unsupported` from `file_rows`.
    #[error("expected ProjectError::Unsupported from file_rows on unsupported language")]
    UnsupportedFileRowsDidNotRefuse,
    /// Calling `project` with unrelated `wanted` relations failed instead of short-circuiting.
    #[error("project with unrelated wanted relations failed: {0}")]
    UnrelatedProjectFailed(ProjectError),
    /// Calling `project` with unrelated `wanted` relations refused a malformed manifest (parser ran!).
    #[error(
        "project with unrelated wanted relations parsed/refused {} manifest(s)",
        usize::from(*.refused_count)
    )]
    UnrelatedProjectParsedManifest {
        /// Number of refused manifests reported despite unrelated `wanted`.
        refused_count: Count,
    },
    /// Calling `project` with unrelated `wanted` relations emitted rows or partials.
    #[error("project with unrelated wanted relations emitted rows or partials")]
    UnrelatedProjectEmittedOutput,
}

/// Why a language adapter failed the uniform H3 syntax-rendering capability contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RenderContractError {
    /// Declared `render_support()` did not match expected capability.
    #[error("expected render_support() == {expected:?}, got {actual:?}")]
    RenderSupportMismatch {
        /// Expected syntax-rendering capability.
        expected: RenderSupport,
        /// Actual syntax-rendering capability reported by the adapter.
        actual: RenderSupport,
    },
    /// Walking the recognized sample file failed.
    #[error("render contract walk failed: {0}")]
    WalkFailed(#[from] WalkError),
    /// Non-rendering language returned an outcome other than canonical `RenderOutcome::Unsupported(24)`.
    #[error("non-rendering language did not return canonical RenderOutcome::Unsupported(24)")]
    NonCanonicalUnsupportedOutcome,
    /// Rendering language returned an unexpected `WalkError` on an unknown probe context.
    #[error("rendering language errored on unknown probe context: {0}")]
    RenderProbeFailed(WalkError),
    /// Walk callback was never invoked.
    #[error("render contract walk never invoked visit callback")]
    NoVisit,
}
