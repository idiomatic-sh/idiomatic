//! SQL syntax vocabulary publication contract.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Publishes the complete SQL grammar vocabulary and exact static child-kind closures.
pub(crate) trait SyntaxServicePort: Clone + Send + Sync + 'static {
    /// Return the static SQL `WalkVocabulary`.
    fn vocabulary(&self) -> WalkVocabulary;
}
