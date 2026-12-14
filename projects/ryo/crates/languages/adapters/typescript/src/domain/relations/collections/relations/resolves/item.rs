//! TypeScript `resolves` rows: each type reference to a single identifier, with the declaration, import or type parameter the parser's
//! semantic pass binds the name to where it is written.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::resolutions::interface::Resolutions as _;
use crate::domain::resolutions::service::ResolutionsService;

/// Reads the `resolves` rows of one TypeScript file from its syntax tree.
pub(crate) struct ResolvesItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ResolvesItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `resolves` from the walked file: every row of the file, once.
ryo_language::fills! {
    ResolvesItem<I> => ryo_language::Resolves, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        ResolutionsService::new(kit).resolves_rows(file, words, rows);
    }
}
