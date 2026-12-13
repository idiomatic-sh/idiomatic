//! The `qualification` concept's interface.

use super::types::Version;
use ryo_language::NameText;

/// Look up the version of an individual builtin.
pub(crate) trait BuiltinCatalog {
    /// Returns the first Python version providing builtin `name`, if it is a known builtin.
    #[must_use = "returns a value that should be used by the caller"]
    fn builtin_named(&self, name: NameText<'_>) -> Option<Version>;
}

/// Resolve the canonical spelling of a builtin through the selected dictionary policy.
pub(crate) trait BuiltinNames {
    /// Per-file cache for names from the vocabulary.
    type Cache;

    /// Intern one builtin in the demand dictionary, reusing its cached handle.
    fn builtin_word(
        &self,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        held: &mut Self::Cache,
        name: NameText<'static>,
    ) -> ryo_language::Symbol;
}

/// The measured projection of Python's builtin catalog.
pub(crate) trait Qualification: BuiltinCatalog {
    /// The name policy selected by the linked worker.
    type Names: BuiltinNames;

    /// Emit names and introduction versions in vocabulary order.
    fn builtin_rows(
        &self,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        held: &mut <Self::Names as BuiltinNames>::Cache,
        emit: impl FnMut(ryo_language::Symbol, Version),
    );
}
