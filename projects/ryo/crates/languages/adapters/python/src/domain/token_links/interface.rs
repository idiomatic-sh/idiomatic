//! The `token_links` concept's interface.

use super::types::{LinkKind, Opener, Pairing, TokenAt, TokenLink};
use ryo_language::NameText;

/// The `token_links` concept interface.
pub(crate) trait TokenLinks {
    /// Worker bound at provider construction.
    type Scanner<I: ryo_language::Instruments>: ScanLinks;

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
