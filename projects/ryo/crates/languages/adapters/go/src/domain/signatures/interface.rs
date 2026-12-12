//! Contract for the `signatures` domain concept.

use super::types::{Callable, Listing, Signature, SignatureParam};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::Position;

/// Operations for reading Go function signatures, parameter lists, and callable owners.
pub(crate) trait Signatures {
    /// The file writer associated with these syntax readers.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteSignatures;
    /// Borrow the kit from the enclosing worker for a requested batch.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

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

/// Stream the rows of the requested relation in syntax order.
pub(crate) trait WriteSignatures {
    /// Stream function rows from one Go file.
    fn function_rows(
        &self,
        tree: &WalkedTree<'_>,
        words: &WalkWords<'_>,
        rows: &mut impl ryo_language::Rows<ryo_language::FunctionRow>,
    );
    /// Stream parameter rows from one Go file.
    fn parameter_rows(
        &self,
        tree: &WalkedTree<'_>,
        words: &WalkWords<'_>,
        rows: &mut impl ryo_language::Rows<ryo_language::ParameterRow>,
    );
}
