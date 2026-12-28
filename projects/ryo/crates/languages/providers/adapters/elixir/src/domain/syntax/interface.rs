//! Port publishing the Elixir `WalkVocabulary`.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Static Elixir grammar vocabulary publisher.
pub(crate) trait SyntaxServicePort: Send + Sync + 'static {
    /// Publish the full Elixir `WalkVocabulary` including static production closures.
    fn vocabulary(&self) -> WalkVocabulary;
}
