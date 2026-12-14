//! TypeScript visibility rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::visibilities::interface::Visibilities as _;
use crate::domain::visibilities::service::VisibilitiesService;

/// Reads the `visibility` rows of one TypeScript file from its syntax tree.
pub(crate) struct VisibilityItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> VisibilityItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `visibility` from the walked file: every row of the file, once.
ryo_language::fills! {
    VisibilityItem<I> => ryo_language::Visibility, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        VisibilitiesService::new(kit).visibility_rows(file, words, rows);
    }
}
