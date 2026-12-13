//! Readers available to HTML relation items.

use crate::domain::file_view::interface::FileView;
use crate::domain::walked_values::interface::WalkedValues;
use ryo_language::DiagnosticRows;

/// Borrow file operations bound to the linked walk.
pub(crate) trait ReadFile {
    /// DOM and row cell operations.
    type View: FileView;
    /// HTML-specific relation writers.
    type Values: WalkedValues;
    /// Recovered syntax diagnostics.
    type Diagnostics: DiagnosticRows;

    /// Read DOM elements and their properties.
    fn view(&self) -> &Self::View;
    /// Read the document's declarations, references, sections and prose.
    fn values(&self) -> &Self::Values;
    /// Read parser errors retained on the tree.
    fn diagnostics(&self) -> &Self::Diagnostics;
}
