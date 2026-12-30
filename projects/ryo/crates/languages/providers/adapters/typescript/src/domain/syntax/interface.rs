//! Grammar vocabulary contract for the TypeScript syntax domain.

use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// TypeScript grammar vocabulary and static closure provider.
pub(crate) trait SyntaxServicePort {
    /// Build the TypeScript grammar vocabulary for the walk engine.
    fn vocabulary(&self) -> WalkVocabulary;
}
