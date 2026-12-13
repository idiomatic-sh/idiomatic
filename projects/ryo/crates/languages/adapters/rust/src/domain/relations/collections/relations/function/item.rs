//! The `function` relation of the language: every `fn` item with a name, free or associated, nested or not, is a row.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::scopes::interface::{Scopes as _, WriteScopes as _};
use crate::domain::scopes::service::ScopesService;
use ryo_language::{Dictionary, Function, FunctionRow, Rows};

/// The reader implementing the `function` relation's rows.
pub(crate) struct FunctionItem;

impl RustFill for FunctionItem {
    type Relation = Function;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<FunctionItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method FunctionItem, kit => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<FunctionRow>) {
            ScopesService.writer(kit).function_rows(view.split(file), words, rows);
        }
    }
}
