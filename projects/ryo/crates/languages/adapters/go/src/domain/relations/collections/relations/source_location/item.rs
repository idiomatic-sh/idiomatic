//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::{FileView as _, Locations as _};
use crate::domain::file_view::service::FileViewService;

use ryo_language::FillItem;
use ryo_language::SourceLocation;

/// Fills the `source_location` rows of one Go file from its tree.
pub(super) struct SourceLocationItem<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I> SourceLocationItem<I> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> FillItem for SourceLocationItem<I> {
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = SourceLocation;
    ryo_language::fills! {
        method SourceLocationItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::SourceLocationRow>,
        ) {
            FileViewService.locations(&self.instruments).source_location_rows(&file.tree, &mut file.scratch.line_starts, rows);
        }
    }
}
