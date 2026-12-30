//! Port publishing the static JSON `WalkVocabulary`.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Supplies JSON's static grammar vocabulary and child-kind closures.
pub(crate) trait SyntaxServicePort: Clone + Send + Sync + 'static {
    /// Return the static JSON `WalkVocabulary`.
    fn vocabulary(&self) -> WalkVocabulary;
}
