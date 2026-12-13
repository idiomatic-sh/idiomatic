//! The `static_call` relation of the language: a call whose callee is a path written out, or a method called by name.

use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::references::interface::{References as _, WriteReferences as _};
use crate::domain::references::service::ReferencesService;
use ryo_language::{Dictionary, Rows, StaticCall, StaticCallRow};

/// The reader implementing the `static_call` relation's rows.
pub(crate) struct StaticCallItem;

impl RustFill for StaticCallItem {
    type Relation = StaticCall;

    ryo_language::fills! {
        method StaticCallItem, kit;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<StaticCallRow>) {
            ReferencesService.writer(kit).static_call_rows(FileViewService.split(file), words, rows);
        }
    }
}
