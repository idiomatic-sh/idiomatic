//! Contract for the `definitions` domain concept.

use super::types::{Annotation, Assignment, Binding, Declaration, DeclarationShape};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::signatures::types::SignatureRefinement;
use ryo_language::{Position, Rows, Symbol};

/// Operations for extracting Go declarations, type annotations, and string-literal assignments.
pub(crate) trait Definitions {
    /// Whether a child occupies a binding position in a declaration.
    fn binding(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        holder: Position,
        ident: Position,
    ) -> Binding;
    /// Interns a Go refinement word into `symbols`.
    fn word(
        &self,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        text: SignatureRefinement,
    ) -> Symbol;
    /// Classifies the declaration shape of `at`.
    fn shape(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> DeclarationShape;
    /// Extracts a function or method declaration at `at`.
    fn function_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration>;
    /// Extracts a label declaration at `at`.
    fn label_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration>;
    /// Extracts a type declaration at `at`.
    fn type_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration>;
    /// Iterates constant/variable declarations at a `ValueSpec`.
    fn value_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a;
    /// Extracts an import declaration at `at`.
    fn import_declaration(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Declaration>;
    /// Iterates field/parameter/method/type-parameter declarations at a `Field`.
    fn field_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a;
    /// Iterates short variable / range / type-switch variable declarations at `at`.
    fn variable_declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a;
    /// Resolves the interned name symbol written by `declaration`.
    fn declared_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        declaration: &Declaration,
    ) -> Option<Symbol>;
    /// Iterates type annotations attached to declarations at `at`.
    fn annotations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Annotation> + 'a;
    /// Iterates string-literal declaration initializers at `at`.
    fn initializers<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Assignment> + 'a;
    /// Iterates every declaration emitted by `at`.
    fn declarations<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Declaration> + 'a;

    /// Stream the declarations of a file in syntax-kind order.
    fn defines_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl Rows<ryo_language::DefinesRow>,
    );

    /// Stream string-literal assignments and their owning scopes.
    fn assigns_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        rows: &mut impl Rows<ryo_language::AssignsRow>,
    );

    /// Stream the written annotations of declarations in this file.
    fn annotates_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl Rows<ryo_language::AnnotatesRow>,
    );
}
