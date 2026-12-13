//! Readers shared by TOML relation items.
use crate::domain::file_view::interface::FileView;
use crate::domain::walked_documents::interface::WalkedDocuments;
use crate::domain::walked_values::interface::WalkedValues;
use ryo_language::DiagnosticRows;

/// The provider selects the readers before a file is walked.
pub(crate) trait ReadFile {
    /// Syntax and cells.
    type View: FileView;
    /// Lazy document model.
    type Documents: WalkedDocuments;
    /// Typed values.
    type Values: WalkedValues;
    /// Parser reports.
    type Diagnostics: DiagnosticRows;
    /// Access the syntax.
    fn view(&self) -> &Self::View;
    /// Resolve the model on its first use.
    fn documents(&self) -> &Self::Documents;
    /// Write typed values.
    fn values(&self) -> &Self::Values;
    /// Read parser reports.
    fn diagnostics(&self) -> &Self::Diagnostics;
}
