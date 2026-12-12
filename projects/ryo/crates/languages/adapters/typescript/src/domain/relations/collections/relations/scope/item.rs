//! TypeScript scope rows from its standard syntax tree.

use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::scopes::interface::{Scopes as _, WriteScopes as _};
use crate::domain::scopes::service::ScopesService;

/// Reads the `scope` rows of one TypeScript file from its syntax tree.
pub(crate) struct ScopeItem;

// The engine fills `scope` from the walked file: every row of the file, once.
ryo_language::fills! {
    ScopeItem => ryo_language::Scope, walk(TypeScriptWalk) |file, _words, rows, kit| {
        ScopesService.writer(kit).scope_rows(file, rows);
    }
}
