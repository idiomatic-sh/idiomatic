//! The `indent_region` concept's interface.

use crate::domain::layout_facts::types::IndentationRegion;
use crate::domain::node::types::SyntaxFile;
use ryo_language::Instruments;

use ryo_language::Dictionary;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::connection::types::FileRows;

/// The `indent_region` concept interface.
pub(crate) trait IndentRegionServicePort {
    /// The observer shared with each bound output.
    type Recorder: Instruments;
    /// Borrow the worker's selected observer.
    fn instruments(&self) -> &Self::Recorder;

    /// Bind a destination for the duration of one request.
    type Projection<'a, Out: TableFill + ?Sized + 'a>: From<(&'a Self, &'a mut Out)>
        + IndentProjectionServicePort
    where
        Self: 'a;
}

/// A borrowed indentation worker bound to one destination.
pub(crate) trait IndentProjectionServicePort {
    /// Fills `indent-region` rows for `file` directly into the bound sink, interning indentation prefixes in `words`.
    fn fill(
        &mut self,
        file: &SyntaxFile<'_>,
        regions: &mut Vec<IndentationRegion>,
        open: &mut Vec<IndentationRegion>,
        words: &mut Dictionary,
    ) -> FileRows;
}
