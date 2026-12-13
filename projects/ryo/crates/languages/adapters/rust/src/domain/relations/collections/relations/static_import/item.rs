//! The `static_import` relation of the language: each name a `use` brings into scope, by the path it imports.

use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::imports::interface::Imports as _;
use crate::domain::imports::service::ImportsService;
use ryo_language::{Dictionary, Rows, StaticImport, StaticImportRow};

/// The reader implementing the `static_import` relation's rows.
pub(crate) struct StaticImportItem;

impl RustFill for StaticImportItem {
    type Relation = StaticImport;

    ryo_language::fills! {
        method StaticImportItem, kit;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<StaticImportRow>,
        ) {
            ImportsService::new(kit).static_import_rows(FileViewService.split(file), words, rows);
        }
    }
}
