//! Contract for lexical scope ownership and function declaration names in TypeScript trees.
use super::types::{Declaredness, LexicalScope};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Dictionary;
use ryo_language::FunctionRow;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::ScopeRow;
use ryo_language::Symbol;

/// Operations over lexical environments and declared functions.
pub(crate) trait ScopesServicePort: Clone + Send + Sync + 'static {
    /// Recorder selected by the worker that owns this reader.
    type Instruments: InstrumentsPort;

    /// Whether `kind` introduces a new lexical scope.
    fn opens(&self, kind: Kind) -> LexicalScope;
    /// Nearest enclosing lexical scope position (root owns itself).
    fn enclosing(&self, tree: &TypeScriptFile<'_>, at: Position) -> Position;
    /// File-qualified `NodeId` of the nearest enclosing scope of `at`.
    fn owner(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId;
    /// Whether the function node at `at` is a declaration, method body, or expression.
    fn function_form(&self, tree: &TypeScriptFile<'_>, at: Position) -> Declaredness;
    /// Explicit callable name symbol for `at`, or unknown for anonymous functions.
    fn function_name(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol;

    /// Write the scope rows of one TypeScript file.
    type ScopeRows<'a, Out: RowsServicePort<ScopeRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + ScopeRowsServicePort
    where
        Self: 'a;
    /// Write the function rows of one TypeScript file.
    type FunctionRows<'a, Out: RowsServicePort<FunctionRow> + 'a>: From<(&'a Self, &'a mut Out)>
        + FunctionRowsServicePort
    where
        Self: 'a;
}

/// Borrow the destination for the current file.
pub(crate) trait ScopeRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn scope_rows(&mut self, file: &TypeScriptFile<'_>);
}

/// Borrow the destination for the current file.
pub(crate) trait FunctionRowsServicePort {
    /// Stream the selected rows without buffering a second copy.
    fn function_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary);
}
