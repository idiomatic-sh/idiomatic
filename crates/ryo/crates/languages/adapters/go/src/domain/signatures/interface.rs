//! Contract for the `signatures` domain concept.

use super::types::{Callable, Listing, Signature, SignatureParam};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::Position;

/// Operations for reading Go function signatures, parameter lists, and callable owners.
pub(crate) trait Signatures {
    /// Returns the parsed parts of a function declaration, literal, or interface method.
    fn signature(&self, tree: &WalkedTree<'_>, function: Position) -> Signature;
    /// Classifies the role of a `FieldList` node.
    fn listing(&self, tree: &WalkedTree<'_>, list: Position) -> Option<Listing>;
    /// Returns the callable node owning a receiver, parameter, or result `FieldList`.
    fn callable(&self, tree: &WalkedTree<'_>, list: Position) -> Option<Callable>;
    /// Iterates the parameters, receiver, or named results declared by `field`.
    fn parameters<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        symbols: &'a WalkWords<'_>,
        field: Position,
    ) -> impl Iterator<Item = SignatureParam> + 'a;
}
