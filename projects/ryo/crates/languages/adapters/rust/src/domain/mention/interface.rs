//! Rust identifier mentions are emitted by the named relation callback.
use super::types::RustMention;
use crate::domain::file_view::types::RustFile;
use ryo_language::Dictionary;
/// Classify and encode mentions in the registration's declared column order.
pub(crate) trait MentionServicePort {
    /// Stream one complete row for each identifier inside a token tree.
    fn fill(
        &self,
        file: &mut RustFile<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = RustMention>;
}
