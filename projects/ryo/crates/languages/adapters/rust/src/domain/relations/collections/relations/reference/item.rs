//! The `reference` relation of the language: a path used where it is not declared, by the name it writes.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::references::interface::References as ReferencesPort;
use ryo_language::{Dictionary, Reference, ReferenceRow, Rows};

/// The reader implementing the `reference` relation's rows.
pub(crate) struct ReferenceItem;

impl RustFill for ReferenceItem {
    type Relation = Reference;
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
> RustFillRows<ReferenceItem>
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
        method ReferenceItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<ReferenceRow>) {
            view.writers.references.reference_rows(view.split(file), words, rows);
        }
    }
}
