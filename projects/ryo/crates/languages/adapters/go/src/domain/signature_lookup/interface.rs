//! Contract for the `signature_lookup` domain concept.

use super::types::{Callable, Listing, Signature};
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;

/// Operations for reading Go function signatures, parameter lists, and callable owners.
pub(crate) trait SignatureLookupServicePort {
    /// Returns the parsed parts of a function declaration, literal, or interface method.
    fn signature(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        function: Position,
    ) -> Signature;
    /// Classifies the role of a `FieldList` node.
    fn listing(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Listing>;
    /// Returns the callable node owning a receiver, parameter, or result `FieldList`.
    fn callable(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        list: Position,
    ) -> Option<Callable>;
}
