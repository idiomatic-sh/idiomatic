//! The `qualification` concept's interface.

use super::types::Version;
use ryo_language::NameText;

/// The `qualification` concept interface.
pub(crate) trait Qualification {
    /// Returns the first Python version providing builtin `name`, if it is a known builtin.
    #[must_use = "returns a value that should be used by the caller"]
    fn builtin_named(&self, name: NameText<'_>) -> Option<Version>;
}
