//! Contract for locating string literal tokens in Rust syntax trees.

use ryo_language::{Position, Tree};

/// Locates readable string literal tokens in a Rust file.
pub(crate) trait StringLiteralsServicePort {
    /// Write decoded strings with their owners and import roles.
    fn string_literal_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
    );

    /// Returns the string token position for a literal node or standalone attribute/ABI string token.
    fn string_token(&self, tree: &Tree<'_>, at: Position) -> Option<Position>;
}
