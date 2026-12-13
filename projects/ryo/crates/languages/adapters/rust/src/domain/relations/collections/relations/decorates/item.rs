//! The `decorates` relation of the language: an attribute of the declaration it is on, by the path it names and the arguments it passes, in its place.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::references::interface::{References as _, WriteReferences as _};
use crate::domain::references::service::ReferencesService;
use ryo_language::{Decorates, DecoratesRow, Dictionary, Rows};

/// The reader implementing the `decorates` relation's rows.
pub(crate) struct DecoratesItem;

impl RustFill for DecoratesItem {
    type Relation = Decorates;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<DecoratesItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method DecoratesItem, kit => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<DecoratesRow>) {
            ReferencesService.writer(kit).decorates_rows(view.split(file), words, rows);
        }
    }
}
