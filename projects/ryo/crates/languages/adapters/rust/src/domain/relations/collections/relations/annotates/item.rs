//! The `annotates` relation of the language: the type each named parameter, function result and single-name `let`, `const` and `static` is annotated with, as written.

use crate::domain::bindings::interface::Bindings as BindingsPort;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Annotates, AnnotatesRow, Dictionary, Rows};

/// The reader implementing the `annotates` relation's rows.
pub(crate) struct AnnotatesItem;

impl RustFill for AnnotatesItem {
    type Relation = Annotates;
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
> RustFillRows<AnnotatesItem>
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
        method AnnotatesItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<AnnotatesRow>) {
            view.writers.bindings.annotates_rows(view.split(file), words, rows);
        }
    }
}
