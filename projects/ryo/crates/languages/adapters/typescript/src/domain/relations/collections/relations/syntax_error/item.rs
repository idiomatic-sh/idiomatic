//! The parser's diagnostics, including malformed UTF-8, recovered syntax, and lazily computed
//! `oxc_semantic` early errors.

use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::syntax::constants::{
    DIAGNOSTIC_CODE_UNSPECIFIED, DIAGNOSTIC_IMPACT_INCOMPLETE, DIAGNOSTIC_PHASE_PARSE,
};
use ryo_language::{
    Cells as _, CellsService, ChildOrdinal, DiagnosticRows as _, DiagnosticRowsService,
    Intern as _, Symbol, TextBytes, TreeText as _,
};

/// Reads the `syntax-error` rows of one TypeScript file from its syntax tree and lazy semantics.
pub(crate) struct SyntaxErrorItem;

// The engine fills `syntax-error` from the walked file: parser diagnostics plus semantic early errors.
ryo_language::fills! {
    SyntaxErrorItem => ryo_language::SyntaxError, walk(TypeScriptWalk) |file, words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::SyntaxError as ryo_language::RelationsItem>::Row;
        DiagnosticRowsService::new(kit).write_diagnostics(file.table, file.file, words, rows);
        if let Some(semantics) = file.semantics {
            let base = usize::from(file.table.syntax_error_count());
            for (offset, diag) in semantics.diagnostics.iter().enumerate() {
                let ordinal = ChildOrdinal::from(
                    u32::try_from(base.saturating_add(offset)).unwrap_or(u32::MAX),
                );
                let message = Symbol::from(u32::from(
                    words.intern(TextBytes::from(diag.message.0.as_bytes())),
                ));
                let phase = Symbol::from(u32::from(
                    words.intern(TextBytes::from(DIAGNOSTIC_PHASE_PARSE)),
                ));
                let impact = Symbol::from(u32::from(
                    words.intern(TextBytes::from(DIAGNOSTIC_IMPACT_INCOMPLETE)),
                ));
                let code = Symbol::from(u32::from(
                    words.intern(TextBytes::from(DIAGNOSTIC_CODE_UNSPECIFIED)),
                ));
                rows.write(Row {
                    id: CellsService.diagnostic_id(file.file, ordinal),
                    message,
                    phase,
                    impact,
                    code,
                    file: file.file,
                    span: diag.span,
                });
            }
        }
    }
}
