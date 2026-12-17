//! TypeScript decorates rows.
use crate::domain::decorations::interface::DecoratesRowsServicePort as _;
use crate::domain::decorations::interface::DecorationsServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::Decorates;

/// Reads the `decorates` rows of one TypeScript file from its syntax tree.
pub(super) struct DecoratesItem<I, D> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound decorations operations.
    decorations: D,
}

impl<I, D> DecoratesItem<I, D> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, decorations: D) -> Self {
        Self {
            instruments,
            decorations,
        }
    }
}

// The engine fills `decorates` from the walked file: every row of the file, once.
ryo_language::fills! {
    DecoratesItem<I, D: DecorationsServicePort<Instruments = I>> => Decorates,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        D::DecoratesRows::from((&owner.decorations,rows)).decorates_rows(file, words);
    }
}
