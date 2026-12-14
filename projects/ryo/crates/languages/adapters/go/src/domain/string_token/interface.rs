//! Look up literal tokens in a parsed file.
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;

/// Locate the string literal token without interning a name.
pub(crate) trait StringTokenServicePort {
    /// Returns the `Token::String` child of a `BasicLit`, if present.
    fn string_token(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position>;
}
