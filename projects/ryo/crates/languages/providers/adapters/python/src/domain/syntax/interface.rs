//! The `syntax` concept's interface: static Python grammar vocabulary publication.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Publish the static Python grammar vocabulary and production closure.
pub(crate) trait SyntaxServicePort {
    /// Build the Python walk vocabulary.
    #[must_use = "returns the Python walk vocabulary"]
    fn vocabulary(&self) -> WalkVocabulary;
}
