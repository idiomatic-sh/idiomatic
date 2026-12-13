//! The `scope` relation of the language: the file, and each function, method and function literal, each under the scope that
//! encloses it, the file's for the outermost; the file encloses itself. A `go.mod` is a file of the module too, and encloses itself.

use crate::domain::file_view::types::GoFile;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::interface::WriteScopes as _;
use crate::domain::scopes::service::ScopesService;
use ryo_language::Scope;

/// The reader the `parse` contract hands the `scope` relation to, which reads its rows from a file's tree.
pub(crate) struct ScopeItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ScopeItem<I> => Scope, file('f, GoFile<'f, I>) |file, _words, rows, kit| {
        ScopesService.writer(kit).scope_rows(&file.tree, rows);
    }
}
