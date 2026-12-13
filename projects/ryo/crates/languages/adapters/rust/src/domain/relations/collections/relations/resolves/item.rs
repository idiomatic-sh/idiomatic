//! The `resolves` relation of the language: each type written as a path of one name, with the declaration, import or type parameter
//! that binds the name where it is written.

use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::resolutions::interface::Resolutions as _;
use crate::domain::resolutions::service::ResolutionsService;
use ryo_language::{Dictionary, Resolves, ResolvesRow, Rows};

/// The reader implementing the `resolves` relation's rows.
pub(crate) struct ResolvesItem;

impl RustFill for ResolvesItem {
    type Relation = Resolves;

    ryo_language::fills! {
        method ResolvesItem, kit;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<ResolvesRow>) {
            ResolutionsService::new(kit).resolves_rows(FileViewService.split(file), words, rows);
        }
    }
}
