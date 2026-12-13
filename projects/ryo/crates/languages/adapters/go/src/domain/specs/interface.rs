//! Contract for the `specs` domain concept.

use super::types::{Declares, Underlying};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::{NodeId, Position, Symbol};

/// Operations for reading Go `ValueSpec`, `TypeSpec`, and `ImportSpec` declarations.
pub(crate) trait Specs {
    /// The file writer associated with these syntax readers.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteResolutions;
    /// Borrow the enclosing worker's kit for a file batch.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Returns what the enclosing `GenDecl` of `spec` declares.
    fn declares(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Declares>;
    /// Iterates the names declared by a `ValueSpec`.
    fn names<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Returns the explicit type node of a `ValueSpec`, if present.
    fn value_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position>;
    /// Returns the declared type node of a `TypeSpec`.
    fn declared_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position>;
    /// Classifies the underlying kind of a `TypeSpec` (`Structure`, `Interface`, `Alias`, `Other`).
    fn underlying(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Underlying;
    /// Returns the leading identifier name of a `TypeSpec` or `ImportSpec`.
    fn name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position>;
    /// Returns the explicit package alias identifier of an `ImportSpec`.
    fn import_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position>;
    /// Returns the import path string literal of an `ImportSpec`.
    fn import_path(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        spec: Position,
    ) -> Option<Position>;
    /// Returns `Some(ident)` when `ident` stands in a syntactic type position.
    fn written_as_type(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> Option<Position>;
    /// Resolves the innermost `TypeSpec` binding `name` enclosing `at`.
    fn binding_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
        name: Symbol,
    ) -> Option<Position>;
    /// Returns the owning `TypeSpec`, `FuncDecl`, or file `NodeId` enclosing `at`.
    fn holder(&self, tree: &WalkedTree<'_, impl ryo_language::Instruments>, at: Position)
    -> NodeId;
}

/// File-level resolves rows for the requested tree.
pub(crate) trait WriteResolutions {
    /// Stream resolves rows from one Go file.
    fn resolves_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ResolvesRow>,
    );
}
