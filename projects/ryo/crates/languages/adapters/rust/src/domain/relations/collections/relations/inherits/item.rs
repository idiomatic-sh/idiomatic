//! The `inherits` relation of the language: a supertrait a trait requires, and a trait an `impl` implements, for whatever type.

use crate::domain::declarations::interface::{Declarations as _, WriteDeclarations as _};
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Dictionary, Inherits, InheritsRow, Rows};

/// The reader implementing the `inherits` relation's rows.
pub(crate) struct InheritsItem;

impl RustFill for InheritsItem {
    type Relation = Inherits;

    ryo_language::fills! {
        method InheritsItem, kit;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<InheritsRow>) {
            DeclarationsService.writer(kit).inherits_rows(FileViewService.split(file), words, rows);
        }
    }
}
