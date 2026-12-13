//! The `visibility` relation of the language: the visibility an item, a field or a variant is written with, as written.

use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::visibilities::interface::Visibilities as _;
use crate::domain::visibilities::service::VisibilitiesService;
use ryo_language::{Dictionary, Rows, Visibility, VisibilityRow};

/// The reader implementing the `visibility` relation's rows.
pub(crate) struct VisibilityItem;

impl RustFill for VisibilityItem {
    type Relation = Visibility;

    ryo_language::fills! {
        method VisibilityItem, kit;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<VisibilityRow>) {
            VisibilitiesService::new(kit).visibility_rows(FileViewService.split(file), words, rows);
        }
    }
}
