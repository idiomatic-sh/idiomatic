//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::FilesystemLineCountColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("filesystem.line-count");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: FilesystemLineCountColumn) -> NameRef<'static> {
    match column {
        FilesystemLineCountColumn::Path => constants::PATH,
        FilesystemLineCountColumn::Lines => wrap_name_ref("lines"),
    }
}
