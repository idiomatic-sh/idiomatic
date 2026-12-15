//! Prepare a glob for direct matching over a subject.
use super::types::{GlobText, OwnedGlobText};

/// Retain an authored pattern with its mandatory literal range.
pub(crate) trait GlobPatternServicePort {
    /// Determine which literal must occur in each matching subject.
    fn prepare_pattern(&self, pattern: GlobText<'_>) -> OwnedGlobText;
}
