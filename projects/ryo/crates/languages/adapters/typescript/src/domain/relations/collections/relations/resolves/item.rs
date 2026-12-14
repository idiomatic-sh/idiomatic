//! TypeScript `resolves` rows: each type reference to a single identifier, with the declaration, import or type parameter the parser's
//! semantic pass binds the name to where it is written.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::resolutions::interface::ResolutionsServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, R> FillItem for ResolvesItem<I, R>
where
    I: Instruments,
    R: ResolutionsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::Resolves;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method ResolvesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.resolutions.resolves_rows(file, words, rows);
        }
    }
}
