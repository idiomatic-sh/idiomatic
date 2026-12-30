//! Port publishing the static TOML `WalkVocabulary`.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Supplies TOML's static grammar vocabulary and child-kind closures.
pub(crate) trait SyntaxServicePort: Clone + Send + Sync + 'static {
    /// Return the static TOML `WalkVocabulary`.
    fn vocabulary(&self) -> WalkVocabulary;
}
