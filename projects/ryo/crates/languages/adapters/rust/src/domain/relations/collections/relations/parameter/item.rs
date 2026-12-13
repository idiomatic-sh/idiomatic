//! The `parameter` relation of the language: a parameter of a function, a method or a closure.

use crate::domain::bindings::interface::{Bindings as _, WriteBindings as _};
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Dictionary, Parameter, ParameterRow, Rows};

/// The reader implementing the `parameter` relation's rows.
pub(crate) struct ParameterItem;

impl RustFill for ParameterItem {
    type Relation = Parameter;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<ParameterItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method ParameterItem, kit => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<ParameterRow>) {
            BindingsService.writer(kit).parameter_rows(view.split(file), words, rows);
        }
    }
}
