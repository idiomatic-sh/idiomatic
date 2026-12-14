//! Extract per-file module imports for project analysis.

use super::types::Note;
use crate::domain::file_view::types::TypeScriptFile;

/// Extract a complete file note before passing it to the codec.
pub(crate) trait FactNotesServicePort: Send + Sync + 'static {
    /// Collects every module imported by a string specifier in `tree`, in source order.
    fn noted(&self, tree: &TypeScriptFile<'_, impl ryo_language::Instruments>) -> Note;
}
