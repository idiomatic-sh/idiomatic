//! Port publishing the static YAML `WalkVocabulary`.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Supplies YAML's static grammar vocabulary and child-kind closures.
pub(crate) trait SyntaxServicePort: Clone + Send + Sync + 'static {
    /// Return the static YAML `WalkVocabulary`.
    fn vocabulary(&self) -> WalkVocabulary;
}
