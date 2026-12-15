//! Contract for locating string literal tokens in Rust syntax trees.
use crate::domain::file_view::types::FileParts;
use ryo_language::{Dictionary, Position, Rows, StringLiteralRow, Tree};

/// Locates readable string literal tokens in a Rust file.
pub(crate) trait StringLiteralsServicePort {
    /// Write decoded strings with their owners and import roles.
    fn string_literal_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<StringLiteralRow>,
    );

    /// Returns the string token position for a literal node or standalone attribute/ABI string token.
    fn string_token(&self, tree: &Tree<'_>, at: Position) -> Option<Position>;
}
