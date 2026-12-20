//! Contract for the `definitions` domain concept.

use super::types::{
    Annotation, Assignment, Declaration, DeclarationShape, DeclaredName, FoundDeclaration,
};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::signature_lookup::types::SignatureRefinement;
use ryo_language::AnnotatesRow;
use ryo_language::AssignsRow;
use ryo_language::DefinesRow;
use ryo_language::Position;
use ryo_language::Symbol;
/// Operations for extracting Go declarations, type annotations, and string-literal assignments.
pub(crate) trait DefinitionsServicePort {
    /// Interns a Go refinement word into `symbols`.
    fn word(&self, symbols: &WalkWords<'_>, text: SignatureRefinement) -> Symbol;
    /// Classifies the declaration shape of `at`.
    fn shape(&self, tree: &WalkedTree<'_>, at: Position) -> DeclarationShape;
    /// Extracts a function or method declaration at `at`.
    fn function_declaration(&self, tree: &WalkedTree<'_>, at: Position) -> FoundDeclaration;
    /// Extracts a label declaration at `at`.
    fn label_declaration(&self, tree: &WalkedTree<'_>, at: Position) -> FoundDeclaration;
    /// Extracts a type declaration at `at`.
    fn type_declaration(&self, tree: &WalkedTree<'_>, at: Position) -> FoundDeclaration;
    /// Iterates constant/variable declarations at a `ValueSpec`.
    fn value_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a;
    /// Extracts an import declaration at `at`.
    fn import_declaration(&self, tree: &WalkedTree<'_>, at: Position) -> FoundDeclaration;
    /// Iterates field/parameter/method/type-parameter declarations at a `Field`.
    fn field_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a;
    /// Iterates short variable / range / type-switch variable declarations at `at`.
    fn variable_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a;
    /// Resolves the interned name symbol written by `declaration`.
    fn declared_name(
        &self,
        tree: &WalkedTree<'_>,
        symbols: &WalkWords<'_>,
        declaration: &Declaration,
    ) -> DeclaredName;
    /// Iterates type annotations attached to declarations at `at`.
    fn annotations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Annotation> + 'a;
    /// Iterates string-literal declaration initializers at `at`.
    fn initializers<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Assignment> + 'a;
    /// Iterates every declaration emitted by `at`.
    fn declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a;

    /// Stream the declarations of a file in syntax-kind order.
    fn defines_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = DefinesRow> + 'a;

    /// Stream string-literal assignments and their owning scopes.
    fn assigns_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
    ) -> impl Iterator<Item = AssignsRow> + 'a;

    /// Stream the written annotations of declarations in this file.
    fn annotates_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = AnnotatesRow> + 'a;
}
