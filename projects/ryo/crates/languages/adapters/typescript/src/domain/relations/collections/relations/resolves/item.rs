//! TypeScript `resolves` rows: each type reference to a single identifier, with the declaration, import or type parameter the parser's
//! semantic pass binds the name to where it is written.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::resolutions::interface::ResolutionsServicePort;
use crate::domain::resolutions::interface::ResolvesRowsServicePort as _;
use ryo_language::Resolves;

/// Reads the `resolves` rows of one TypeScript file from its syntax tree.
pub(super) struct ResolvesItem<I, R> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound resolutions operations.
    resolutions: R,
}

impl<I, R> ResolvesItem<I, R> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, resolutions: R) -> Self {
        Self {
            instruments,
            resolutions,
        }
    }
}

// The engine fills `resolves` from the walked file: every row of the file, once.
ryo_language::fills! {
    ResolvesItem<I, R: ResolutionsServicePort<Instruments = I>> => Resolves,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        R::ResolvesRows::from((&owner.resolutions,rows)).resolves_rows(file, words);
    }
}
