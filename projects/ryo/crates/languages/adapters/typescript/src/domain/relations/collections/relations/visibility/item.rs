//! TypeScript visibility rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::visibilities::interface::VisibilitiesServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, H> FillItem for VisibilityItem<I, H>
where
    I: Instruments,
    H: VisibilitiesServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::Visibility;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method VisibilityItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.visibilities.visibility_rows(file, words, rows);
        }
    }
}
