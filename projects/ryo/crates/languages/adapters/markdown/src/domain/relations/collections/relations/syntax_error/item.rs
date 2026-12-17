//! Project the parser diagnostics recorded alongside the recovered Markdown tree.
use crate::domain::file_view::types::MarkdownFile;
use ryo_language::SyntaxError;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort;
/// The reader the `walk` use case hands the `syntax_error` relation to, which reads its rows from a file's tree.
pub(super) struct SyntaxErrorItem<I, D> {
    /// Worker recorder.
    instruments: I,
    /// Projects diagnostics using this worker’s dictionary service.
    diagnostics: D,
}
impl<I, D> SyntaxErrorItem<I, D> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, diagnostics: D) -> Self {
        Self {
            instruments,
            diagnostics,
        }
    }
}

ryo_language::fills! {
    SyntaxErrorItem<I, D: DiagnosticsServicePort> => SyntaxError,
    file<'f>(MarkdownFile<'f>) |file, words, rows, _kit, owner| {
        let diagnostics = ryo_language::DiagnosticRows::from(file.syntax.table);
        for row in owner.diagnostics.write_diagnostics(diagnostics, file.syntax.file, words) {
            rows.write(row);
        }
    }
}
