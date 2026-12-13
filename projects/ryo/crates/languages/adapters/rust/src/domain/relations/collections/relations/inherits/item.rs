//! The `inherits` relation of the language: a supertrait a trait requires, and a trait an `impl` implements, for whatever type.

use crate::domain::file_view::interface::WriteDeclarations as _;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Dictionary, Inherits, InheritsRow, Rows};

/// The reader implementing the `inherits` relation's rows.
pub(crate) struct InheritsItem;

impl RustFill for InheritsItem {
    type Relation = Inherits;
}

impl<I: ryo_language::Instruments, V: ReadFile, W> RustFillRows<InheritsItem>
    for FileViewService<I, V, W>
{
    ryo_language::fills! {
        method InheritsItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<InheritsRow>) {
            view.inherits_rows(view.split(file), words, rows);
        }
    }
}
