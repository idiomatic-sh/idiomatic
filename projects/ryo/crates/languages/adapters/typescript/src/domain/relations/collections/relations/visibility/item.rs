//! TypeScript visibility rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::visibilities::interface::Visibilities as _;
use crate::domain::visibilities::service::VisibilitiesService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `visibility` rows of one TypeScript file from its syntax tree.
pub(super) struct VisibilityItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> VisibilityItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `visibility` from the walked file: every row of the file, once.
impl<I> FillItem for VisibilityItem<I>
where
    I: Instruments,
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
            VisibilitiesService::new(kit).visibility_rows(file, words, rows);
        }
    }
}
