//! The `token_links` concept's interface.

use super::types::{LinkKind, Opener, Pairing, TokenAt, TokenLink};
use ryo_language::NameText;

/// The `token_links` concept interface.
pub(crate) trait TokenLinks {
    /// Streaming traversal bound to the requesting layout reader.
    type Scanner<'i, I: ryo_language::Instruments + 'i>: ScanLinks;
    /// Borrow the worker's kit for a complete scan.
    fn scanner<'i, I>(&self, instruments: &'i I) -> Self::Scanner<'i, I>
    where
        I: ryo_language::Instruments;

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
