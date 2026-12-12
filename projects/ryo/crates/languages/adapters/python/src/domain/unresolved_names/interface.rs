//! The `unresolved_names` concept's interface.

use super::types::Unresolved;

use ryo_language::Symbol;

/// The `unresolved_names` concept interface.
pub(crate) trait UnresolvedNames {
    /// Unknown qualified paths reported by this worker.
    type Origins<'i, I: ryo_language::Instruments + 'i>: UnresolvedOrigins;

    /// Bind the worker that reports unresolved qualified names.
    fn origins<'i, I>(&self, instruments: &'i I) -> Self::Origins<'i, I>
    where
        I: ryo_language::Instruments;

    /// The unknown value of `reason`: the same word in every file.
    #[must_use = "returns a value that should be used by the caller"]
    fn unknown(&self, reason: Unresolved) -> Symbol;
}

/// The path of a read without a proven canonical origin.
pub(crate) trait UnresolvedOrigins {
    /// Use the qualified-origin reason, distinct from a dynamic call or wildcard import.
    fn unknown_path(&self) -> Symbol;
}
