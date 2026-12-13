//! The `visibility` relation of the language: the visibility an item, a field or a variant is written with, as written.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::visibilities::interface::Visibilities as _;
use ryo_language::{Dictionary, Rows, Visibility, VisibilityRow};

/// The reader implementing the `visibility` relation's rows.
pub(crate) struct VisibilityItem;

impl RustFill for VisibilityItem {
    type Relation = Visibility;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<VisibilityItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method VisibilityItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<VisibilityRow>) {
            view.visibility_rows(view.split(file), words, rows);
        }
    }
}
