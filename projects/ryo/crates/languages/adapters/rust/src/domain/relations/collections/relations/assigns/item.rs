//! The `assigns` relation of the language: the string literal a single-name `let` binds, linked to the binding and the literal.

use crate::domain::bindings::interface::Bindings as BindingsPort;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Assigns, AssignsRow, Dictionary, Rows};

/// The reader implementing the `assigns` relation's rows.
pub(crate) struct AssignsItem;

impl RustFill for AssignsItem {
    type Relation = Assigns;
}

impl<
    I: ryo_language::Instruments,
    V: ReadFile,
    Attributes,
    Imports,
    Resolutions,
    Strings,
    Visibilities,
    Bindings,
    References,
    Scopes,
    Declarations,
    Numbers,
> RustFillRows<AssignsItem>
    for FileViewService<
        I,
        V,
        crate::domain::file_view::types::RelationWriters<
            Attributes,
            Imports,
            Resolutions,
            Strings,
            Visibilities,
            Bindings,
            References,
            Scopes,
            Declarations,
            Numbers,
        >,
    >
where
    Bindings: BindingsPort,
{
    ryo_language::fills! {
        method AssignsItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<AssignsRow>) {
            view.writers.bindings.assigns_rows(view.split(file), words, rows);
        }
    }
}
