//! Publish the ordered TypeScript-ESTree field vocabulary.

use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Ordered `ESTree` field vocabulary contract.
pub(crate) trait FieldsServicePort {
    /// Collect ordered `ESTree` field names for `WalkVocabulary`.
    fn names(&self) -> FieldNames;
}
