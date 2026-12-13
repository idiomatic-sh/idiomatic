//! The `call_argument` relation of the language: each argument of a call whose callee is a path written out, or of a method called by
//! name, by its place among the arguments.

use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::references::interface::{References as _, WriteReferences as _};
use crate::domain::references::service::ReferencesService;
use ryo_language::{CallArgument, CallArgumentRow, Dictionary, Rows};

/// The reader implementing the `call_argument` relation's rows.
pub(crate) struct CallArgumentItem;

impl RustFill for CallArgumentItem {
    type Relation = CallArgument;

    ryo_language::fills! {
        method CallArgumentItem, kit;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<CallArgumentRow>,
        ) {
            ReferencesService.writer(kit).call_argument_rows(FileViewService.split(file), words, rows);
        }
    }
}
