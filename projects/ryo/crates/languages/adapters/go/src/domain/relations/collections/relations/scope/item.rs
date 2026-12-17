//! The `scope` relation of the language: the file, and each function, method and function literal, each under the scope that
//! encloses it, the file's for the outermost; the file encloses itself. A `go.mod` is a file of the module too, and encloses itself.

use crate::domain::file_view::types::GoFile;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::Scope;
/// The reader the `parse` contract hands the `scope` relation to, which reads its rows from a file's tree.
pub(super) struct ScopeItem<I, C> {
    /// Worker recorder.
    instruments: I,
    /// Bound scope writer.
    scopes: C,
}
impl<I, C> ScopeItem<I, C> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, scopes: C) -> Self {
        Self {
            instruments,
            scopes,
        }
    }
}

ryo_language::fills! {
    ScopeItem<I,C:ScopesServicePort> => Scope, file<'f>(GoFile<'f>) |file, _words, rows, _kit, owner| {
            for row in owner.scopes.scope_rows(&file.tree) { rows.write(row); }
    }
}
