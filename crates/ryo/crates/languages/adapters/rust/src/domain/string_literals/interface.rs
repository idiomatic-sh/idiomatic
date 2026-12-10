//! Contract for locating string literal tokens in Rust syntax trees.

use ryo_language::{Position, Tree};

/// Locates readable string literal tokens in a Rust file.
pub(crate) trait StringLiterals {
    /// Returns the string token position for a literal node or standalone attribute/ABI string token.
    fn string_token(&self, tree: &Tree<'_>, at: Position) -> Option<Position>;
}
