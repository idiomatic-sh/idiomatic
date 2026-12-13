//! The `defines` relation of the language: every name a file declares or brings in, its refinement under its shared kind.

use crate::domain::declarations::interface::{Declarations as _, WriteDeclarations as _};
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Defines, DefinesRow, Dictionary, Rows};

/// The reader implementing the `defines` relation's rows.
pub(crate) struct DefinesItem;

impl RustFill for DefinesItem {
    type Relation = Defines;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<DefinesItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method DefinesItem, kit => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<DefinesRow>) {
            DeclarationsService.writer(kit).defines_rows(view.split(file), words, rows);
        }
    }
}
