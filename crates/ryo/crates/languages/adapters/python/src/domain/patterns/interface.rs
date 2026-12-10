//! The `patterns` concept's interface.

use crate::domain::patterns::types::{Directory, Matching, Pattern};

/// The `patterns` concept interface.
pub(crate) trait Patterns {
    /// Whether the directory `directory` is the one the pattern `pattern` names, both from the same place.
    #[must_use = "returns a value that should be used by the caller"]
    fn matches_directory(&self, pattern: &Pattern, directory: Directory<'_>) -> Matching;
}
