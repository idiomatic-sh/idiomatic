//! Contract for lexical scope ownership and function declaration names in TypeScript trees.

use super::types::{Declaredness, LexicalScope};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NodeId, Position, Symbol};

/// Operations over lexical environments and declared functions.
pub(crate) trait Scopes {
    /// File writer associated with these syntax readers.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteScopes;
    /// Borrow the enclosing worker's kit for a file request.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Whether `kind` introduces a new lexical scope.
    fn opens(&self, kind: Kind) -> LexicalScope;
    /// Nearest enclosing lexical scope position (root owns itself).
    fn enclosing(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position;
    /// File-qualified `NodeId` of the nearest enclosing scope of `at`.
    fn owner(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId;
    /// Whether the function node at `at` is a declaration, method body, or expression.
    fn function_form(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Declaredness;
    /// Explicit callable name symbol for `at`, or unknown for anonymous functions.
    fn function_name(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol;
}

/// File-level writers for the scopes of the requested syntax tree.
pub(crate) trait WriteScopes {
    /// Write the scope rows of one TypeScript file.
    fn scope_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
    );
    /// Write the function rows of one TypeScript file.
    fn function_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FunctionRow>,
    );
}
