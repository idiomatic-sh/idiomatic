//! Port publishing the Go `WalkVocabulary` and static grammar closures.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Publishes the closed Go grammar vocabulary and production closures.
pub(crate) trait SyntaxServicePort: Send + Sync + 'static {
    /// Build the static Go `WalkVocabulary`.
    fn vocabulary(&self) -> WalkVocabulary;
}
