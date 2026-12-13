//! The `assigns` relation of the language: the string literal a single-name `let` binds, linked to the binding and the literal.

use crate::domain::bindings::interface::{Bindings as _, WriteBindings as _};
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Assigns, AssignsRow, Dictionary, Rows};

/// The reader implementing the `assigns` relation's rows.
pub(crate) struct AssignsItem;

impl RustFill for AssignsItem {
    type Relation = Assigns;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<AssignsItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method AssignsItem, kit => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<AssignsRow>) {
            BindingsService.writer(kit).assigns_rows(view.split(file), words, rows);
        }
    }
}
