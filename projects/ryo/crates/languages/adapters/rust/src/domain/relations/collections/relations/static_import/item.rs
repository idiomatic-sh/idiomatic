//! The `static_import` relation of the language: each name a `use` brings into scope, by the path it imports.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::imports::interface::Imports as ImportsPort;
use ryo_language::{Dictionary, Rows, StaticImport, StaticImportRow};

/// The reader implementing the `static_import` relation's rows.
pub(crate) struct StaticImportItem;

impl RustFill for StaticImportItem {
    type Relation = StaticImport;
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
> RustFillRows<StaticImportItem>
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
    Imports: ImportsPort,
{
    ryo_language::fills! {
        method StaticImportItem => view;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<StaticImportRow>,
        ) {
            view.writers.imports.static_import_rows(view.split(file), words, rows);
        }
    }
}
