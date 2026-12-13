//! Contract for extracting per-file module import notes.

use super::types::Note;
use crate::domain::file_view::types::TypeScriptFile;

/// Extract a complete file note before passing it to the codec.
pub(crate) trait ExtractNote {
    /// Collects every module imported by a string specifier in `tree`, in source order.
    fn noted(&self, tree: &TypeScriptFile<'_, impl ryo_language::Instruments>) -> Note;
}
