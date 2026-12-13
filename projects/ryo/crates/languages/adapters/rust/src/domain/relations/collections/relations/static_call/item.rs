//! The `static_call` relation of the language: a call whose callee is a path written out, or a method called by name.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::references::interface::References as ReferencesPort;
use ryo_language::{Dictionary, Rows, StaticCall, StaticCallRow};

/// The reader implementing the `static_call` relation's rows.
pub(crate) struct StaticCallItem;

impl RustFill for StaticCallItem {
    type Relation = StaticCall;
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
> RustFillRows<StaticCallItem>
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
    References: ReferencesPort,
{
    ryo_language::fills! {
        method StaticCallItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<StaticCallRow>) {
            view.writers.references.static_call_rows(view.split(file), words, rows);
        }
    }
}
