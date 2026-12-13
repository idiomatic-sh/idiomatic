//! The `resolves` relation of the language: each type written as a path of one name, with the declaration, import or type parameter
//! that binds the name where it is written.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::resolutions::interface::Resolutions as ResolutionsPort;
use ryo_language::{Dictionary, Resolves, ResolvesRow, Rows};

/// The reader implementing the `resolves` relation's rows.
pub(crate) struct ResolvesItem;

impl RustFill for ResolvesItem {
    type Relation = Resolves;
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
> RustFillRows<ResolvesItem>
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
    Resolutions: ResolutionsPort,
{
    ryo_language::fills! {
        method ResolvesItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<ResolvesRow>) {
            view.writers.resolutions.resolves_rows(view.split(file), words, rows);
        }
    }
}
