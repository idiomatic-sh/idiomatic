//! HTML5 grammar vocabulary publication port.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Publishes the static HTML5 grammar vocabulary and child-kind closures.
pub(crate) trait SyntaxServicePort: Clone + Send + Sync + 'static {
    /// Return the static `WalkVocabulary` for HTML5.
    fn vocabulary(&self) -> WalkVocabulary;
}
