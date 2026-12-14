//! Contract for the `names` domain concept.

use super::types::{Blankness, Callee, Dottedness, Unresolved};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::{Flag, NameText, Position, Symbol, Symbols};

/// Locate the string literal token without interning a name.
pub(crate) trait StringTokenServicePort {
    /// Returns the `Token::String` child of a `BasicLit`, if present.
    fn string_token(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position>;
}

/// Operations for deriving interned names, comments, directives, and unresolved symbols in Go.
pub(crate) trait GoNames: StringTokenServicePort {
    /// The file writer associated with these syntax readers.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteNames;
    /// Borrow the kit from the enclosing worker for a requested batch.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Interns a derived name into a project-level `Symbols` table.
    fn named_symbol(&self, symbols: &mut Symbols, text: NameText<'_>) -> Symbol;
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
    /// Interns a string literal, or returns `Unresolved::NotText`.
    fn string_or_unknown(
        &self,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        decoded: Option<crate::domain::literals::types::Unquoted<'_>>,
    ) -> Symbol;
    /// Returns `Flag::Raised` if the string literal at `at` is an import specifier.
    fn specifier(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Flag;
    /// Returns the local binding name of an `ImportSpec`.
    fn import_binding(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
    /// Returns the target import path symbol of an `ImportSpec`.
    fn import_target(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol>;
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
    /// Classifies a call expression's callee.
    fn callee_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        callee: Position,
    ) -> Callee;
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
    /// Iterates the argument expression positions of a call expression.
    fn arguments_of<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        call: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Returns the direct identifier symbol passed by a call argument, or `NO_SYMBOL`.
    fn passed(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        symbols: &WalkWords<'_, impl ryo_language::Instruments>,
        argument: Position,
    ) -> Symbol;
}

/// Stream the rows of the requested relation in syntax order.
pub(crate) trait WriteNames {
    /// Stream static import rows from one Go file.
    fn static_import_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
    );
    /// Stream static call rows from one Go file.
    fn static_call_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StaticCallRow>,
    );
    /// Stream call argument rows from one Go file.
    fn call_argument_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::CallArgumentRow>,
    );
    /// Stream string literal rows from one Go file.
    fn string_literal_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
    );
}
