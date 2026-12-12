//! TypeScript visibility rows.

use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::visibilities::interface::Visibilities as _;
use crate::domain::visibilities::service::VisibilitiesService;

/// Reads the `visibility` rows of one TypeScript file from its syntax tree.
pub(crate) struct VisibilityItem;

// The engine fills `visibility` from the walked file: every row of the file, once.
ryo_language::fills! {
    VisibilityItem => ryo_language::Visibility, walk(TypeScriptWalk) |file, words, rows, kit| {
        VisibilitiesService::new(kit).visibility_rows(file, words, rows);
    }
}
