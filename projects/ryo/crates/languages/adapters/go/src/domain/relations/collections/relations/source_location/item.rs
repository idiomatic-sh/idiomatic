//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::{FileView as _, Locations as _};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoFile;
use ryo_language::SourceLocation;

/// Fills the `source_location` rows of one Go file from its tree.
pub(crate) struct SourceLocationItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    SourceLocationItem<I> => SourceLocation, file('f, GoFile<'f, I>) |file, _words, rows, kit| {
        FileViewService.locations(kit).source_location_rows(&file.tree, &mut file.scratch.line_starts, rows);
    }
}
