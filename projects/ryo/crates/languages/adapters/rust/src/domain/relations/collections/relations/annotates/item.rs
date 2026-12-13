//! The `annotates` relation of the language: the type each named parameter, function result and single-name `let`, `const` and `static` is annotated with, as written.

use crate::domain::bindings::interface::{Bindings as _, WriteBindings as _};
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Annotates, AnnotatesRow, Dictionary, Rows};

/// The reader implementing the `annotates` relation's rows.
pub(crate) struct AnnotatesItem;

impl RustFill for AnnotatesItem {
    type Relation = Annotates;

    ryo_language::fills! {
        method AnnotatesItem, kit;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<AnnotatesRow>) {
            BindingsService.writer(kit).annotates_rows(FileViewService.split(file), words, rows);
        }
    }
}
