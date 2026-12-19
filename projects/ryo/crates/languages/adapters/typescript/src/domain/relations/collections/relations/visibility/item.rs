//! TypeScript visibility rows.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::visibilities::interface::VisibilitiesServicePort;
use crate::domain::visibilities::interface::VisibilityRowsServicePort as _;
use ryo_language::Visibility;

/// Reads the `visibility` rows of one TypeScript file from its syntax tree.
pub(super) struct VisibilityItem<I, H> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound visibilities operations.
    visibilities: H,
}

impl<I, H> VisibilityItem<I, H> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, visibilities: H) -> Self {
        Self {
            instruments,
            visibilities,
        }
    }
}

// The engine fills `visibility` from the walked file: every row of the file, once.
ryo_language::fills! {
    VisibilityItem<I, H: VisibilitiesServicePort<Instruments = I>> => Visibility,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        H::VisibilityRows::from((&owner.visibilities,rows)).visibility_rows(file, words);
    }
}
