//! The parser's diagnostics, including malformed UTF-8, recovered syntax, and lazily computed
//! `oxc_semantic` early errors.

use crate::domain::file_view::interface::{FileView as _, WriteDiagnostics as _};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;

/// Reads the `syntax-error` rows of one TypeScript file from its syntax tree and lazy semantics.
pub(crate) struct SyntaxErrorItem;

// The engine fills `syntax-error` from the walked file: parser diagnostics plus semantic early errors.
ryo_language::fills! {
    SyntaxErrorItem => ryo_language::SyntaxError, walk(TypeScriptWalk) |file, words, rows, kit| {
        FileViewService.diagnostics(kit).syntax_error_rows(file, words, rows);
    }
}
