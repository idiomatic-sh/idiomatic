//! Port publishing the static Markdown `WalkVocabulary`.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Supplies Markdown's static grammar vocabulary and child-kind closures.
pub(crate) trait SyntaxServicePort: Clone + Send + Sync + 'static {
    /// Return the static Markdown `WalkVocabulary`.
    fn vocabulary(&self) -> WalkVocabulary;
}
