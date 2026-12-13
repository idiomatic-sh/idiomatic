//! Readers available to JSON relation items.

use crate::domain::file_view::interface::FileView;
use crate::domain::walked_values::interface::WalkedValues;
use ryo_language::DiagnosticRows;

/// Borrow file operations bound to the linked walk.
pub(crate) trait ReadFile {
    /// Syntax and row cell operations.
    type View: FileView;
    /// JSON-specific relation writers.
    type Values: WalkedValues;
    /// Recovered syntax diagnostics.
    type Diagnostics: DiagnosticRows;

    /// Read syntax elements and their properties.
    fn view(&self) -> &Self::View;
    /// Read relation values.
    fn values(&self) -> &Self::Values;
    /// Read parser errors retained on the tree.
    fn diagnostics(&self) -> &Self::Diagnostics;
}
