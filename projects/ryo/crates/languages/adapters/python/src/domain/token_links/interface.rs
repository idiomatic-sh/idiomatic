//! The `token_links` concept's interface.

use super::types::{LinkKind, OpenerStack, Pairing, TokenAt, TokenLink};
use ryo_language::Instruments;
use ryo_language::NameText;

/// The `token_links` concept interface.
pub(crate) trait TokenLinksServicePort {
    /// The observer shared with each bound output.
    type Recorder: Instruments;
    /// Borrow the worker's selected observer.
    fn instruments(&self) -> &Self::Recorder;

    /// Public vocabulary belongs to the structural fact, not a linter.
    fn link_kind(&self, kind: LinkKind) -> NameText<'static>;
    /// Bind a destination for the duration of one request.
    type Scan<'a, Out: FnMut(TokenLink) + 'a>: From<(&'a Self, &'a mut Out)> + TokenScanServicePort
    where
        Self: 'a;
}

/// A borrowed token link worker bound to one destination.
pub(crate) trait TokenScanServicePort {
    /// Stream consecutive, matching and enclosing links in native order.
    fn scan(&mut self, tokens: impl Iterator<Item = TokenAt>, stack: &mut OpenerStack) -> Pairing;
}
