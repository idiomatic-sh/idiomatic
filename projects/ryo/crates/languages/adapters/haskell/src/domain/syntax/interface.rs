//! Grammar vocabulary publication contract for the Haskell provider.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Publishes the static Haskell grammar vocabulary and production closures.
pub(crate) trait SyntaxServicePort: Send + Sync {
    /// Return the static Haskell grammar vocabulary.
    fn vocabulary(&self) -> WalkVocabulary;
}
