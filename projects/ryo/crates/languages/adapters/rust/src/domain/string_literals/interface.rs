//! Contract for locating string literal tokens in Rust syntax trees.
use super::types::StringToken;
use crate::domain::file_view::types::FileParts;
use ryo_language::Dictionary;
use ryo_language::Position;

use ryo_language::StringLiteralRow;
use ryo_language::author::concepts::element_reads::types::Tree;

/// Locates readable string literal tokens in a Rust file.
pub(crate) trait StringLiteralsServicePort {
    /// Write decoded strings with their owners and import roles.
    fn string_literal_rows(
        &self,
        file: &mut FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = StringLiteralRow>;

    /// Returns the string token position for a literal node or standalone attribute/ABI string token.
    fn string_token(&self, tree: &Tree<'_>, at: Position) -> StringToken;
}
