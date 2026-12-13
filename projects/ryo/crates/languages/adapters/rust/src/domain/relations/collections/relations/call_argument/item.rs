//! The `call_argument` relation of the language: each argument of a call whose callee is a path written out, or of a method called by
//! name, by its place among the arguments.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::references::interface::References as ReferencesPort;
use ryo_language::{CallArgument, CallArgumentRow, Dictionary, Rows};

/// The reader implementing the `call_argument` relation's rows.
pub(crate) struct CallArgumentItem;

impl RustFill for CallArgumentItem {
    type Relation = CallArgument;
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
> RustFillRows<CallArgumentItem>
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
        method CallArgumentItem => view;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<CallArgumentRow>,
        ) {
            view.writers.references.call_argument_rows(view.split(file), words, rows);
        }
    }
}
