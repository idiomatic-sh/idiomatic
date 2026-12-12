//! TypeScript function rows from its standard syntax tree.

use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::scopes::interface::{Scopes as _, WriteScopes as _};
use crate::domain::scopes::service::ScopesService;

/// Reads the `function` rows of one TypeScript file from its syntax tree.
pub(crate) struct FunctionItem;

// The engine fills `function` from the walked file: every row of the file, once.
ryo_language::fills! {
    FunctionItem => ryo_language::Function, walk(TypeScriptWalk) |file, words, rows, kit| {
        ScopesService.writer(kit).function_rows(file, words, rows);
    }
}
