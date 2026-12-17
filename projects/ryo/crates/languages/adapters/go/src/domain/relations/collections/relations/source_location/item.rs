//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::SourceLocation;
/// Fills the `source_location` rows of one Go file from its tree.
pub(super) struct SourceLocationItem<I, V> {
    /// Worker recorder.
    instruments: I,
    /// File access selected by the worker.
    views: V,
}
impl<I, V> SourceLocationItem<I, V> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, views: V) -> Self {
        Self { instruments, views }
    }
}

ryo_language::fills! {
    SourceLocationItem<I,V:FileViewServicePort<I>> => SourceLocation, file<'f>(GoFile<'f>) |file, _words, rows, _kit, owner| {
            for row in owner.views.source_location_rows(&file.tree, &mut file.scratch.line_starts) {
                rows.write(row);
            }
    }
}
