//! The `token_links` concept's interface.

use super::types::{LinkKind, Opener, Pairing, TokenAt, TokenLink};
use crate::domain::model_names::types::FixedWords;
use crate::domain::node_projection::types::SyntaxFile;
use ryo_language::NameText;

/// The `token_links` concept interface.
pub(crate) trait TokenLinks: ScanLinks {
    /// One row of the relation: a link between two tokens, its kind written by its handle.
    fn link_row(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        link: TokenLink,
    ) -> ryo_language::TokenLinkRow;

    /// Public vocabulary belongs to the structural fact, not a linter.
    fn link_kind(&self, kind: LinkKind) -> NameText<'static>;
}

/// Link the native token prefix without copying it.
pub(crate) trait ScanLinks {
    /// Stream consecutive, matching and enclosing links in native order.
    fn scan<F>(
        &self,
        tokens: impl Iterator<Item = TokenAt>,
        stack: &mut Vec<Opener>,
        each: &mut F,
    ) -> Pairing
    where
        F: FnMut(TokenLink);
}
