//! Grammar vocabulary publication contract for the Bash provider.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Publishes the static Bash grammar vocabulary and production closures.
pub(crate) trait SyntaxServicePort: Send + Sync {
    /// Return the static Bash grammar vocabulary.
    fn vocabulary(&self) -> WalkVocabulary;
}
