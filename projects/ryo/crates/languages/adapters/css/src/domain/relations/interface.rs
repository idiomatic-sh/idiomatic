//! Readers available to CSS relation items.

use crate::domain::file_view::interface::FileView;
use crate::domain::walked_targets::interface::WalkedTargets;
use ryo_language::DiagnosticRows;

/// Borrow file operations bound to the linked walk.
pub(crate) trait ReadFile {
    /// Syntax and row cell operations.
    type View: FileView;
    /// CSS-specific relation writers.
    type Targets: WalkedTargets;
    /// Recovered syntax diagnostics.
    type Diagnostics: DiagnosticRows;

    /// Read syntax elements and their properties.
    fn view(&self) -> &Self::View;
    /// Read relation targets.
    fn targets(&self) -> &Self::Targets;
    /// Read parser errors retained on the tree.
    fn diagnostics(&self) -> &Self::Diagnostics;
}
