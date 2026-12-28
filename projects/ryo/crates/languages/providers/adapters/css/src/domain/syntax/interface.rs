//! Port publishing the CSS `WalkVocabulary`.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Domain service exposing the CSS grammar vocabulary and static closures.
pub(crate) trait SyntaxServicePort: Clone + Send + Sync + 'static {
    /// Complete CSS grammar vocabulary and static production closures.
    fn vocabulary(&self) -> WalkVocabulary;
}
