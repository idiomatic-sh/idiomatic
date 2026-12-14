//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::FilesystemExecutableColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("filesystem.executable");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: FilesystemExecutableColumn) -> NameRef<'static> {
    match column {
        FilesystemExecutableColumn::Path => constants::PATH,
        FilesystemExecutableColumn::Executable => wrap_name_ref("executable"),
    }
}
