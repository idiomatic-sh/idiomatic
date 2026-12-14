//! Contract for the `names` domain concept.

use super::types::{Blankness, Dottedness, Unresolved};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::{Flag, NameText, Position, Symbol};

/// Operations for deriving interned names, comments, directives, and unresolved symbols in Go.
pub(crate) trait GoNamesServicePort {
    /// Returns the declared unknown symbol for `reason`.
    fn unknown(&self, reason: Unresolved) -> Symbol;
    /// Classifies whether `at` writes a static dotted name.
    fn dottedness(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Dottedness;
    /// Interns the dotted name written by `at`, if any.
    fn dotted(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;
    /// Returns the local binding name of an `ImportSpec`.
    fn import_binding(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
    /// Returns the identifier symbol of an `Ident` node.
    fn name_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> Option<Symbol>;
    /// Classifies whether `ident` is the blank identifier `_`.
    fn blankness(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> Blankness;
    /// Returns the field name induced by an embedded struct field type.
    fn embedded_name(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;
    /// Returns the base dotted type name stripping pointers, parens, and type arguments.
    fn base_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;
    /// Strips comment delimiters and interns the inner comment text.
    fn comment_text(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
    /// Returns `Flag::Raised` if the comment at `at` is a Go doc comment.
    fn documentation(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Flag;
    /// Interns a derived name into a per-file `WalkWords`.
    fn named(
        &self,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol;
    /// Stream static import rows from one Go file.
    fn static_import_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::StaticImportRow> + 'a;
    /// Stream static call rows from one Go file.
    fn static_call_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::StaticCallRow> + 'a;
    /// Stream call argument rows from one Go file.
    fn call_argument_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::CallArgumentRow> + 'a;
    /// Stream string literal rows from one Go file.
    fn string_literal_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::StringLiteralRow> + 'a;
}
