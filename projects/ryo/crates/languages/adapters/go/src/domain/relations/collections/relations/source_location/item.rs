//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::GoFile;
use crate::domain::relations::interface::ReadViews;
use ryo_language::SourceLocation;

/// Fills the `source_location` rows of one Go file from its tree.
pub(crate) struct SourceLocationItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    SourceLocationItem<I> => SourceLocation, file('f, GoFile<'f, I>) readers(readers: ReadViews) |file, _words, rows| {
        readers.views().source_location_rows(&file.tree, &mut file.scratch.line_starts, rows);
    }
}
