//! The `unresolved_names` concept's interface.

use super::types::Unresolved;

use ryo_language::Symbol;

/// The `unresolved_names` concept interface.
pub(crate) trait UnresolvedNames {
    /// The unknown value of `reason`: the same word in every file.
    #[must_use = "returns a value that should be used by the caller"]
    fn unknown(&self, reason: Unresolved) -> Symbol;
}
