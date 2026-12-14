//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::FilesystemLineColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("filesystem.line");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: FilesystemLineColumn) -> NameRef<'static> {
    match column {
        FilesystemLineColumn::File => constants::FILE,
        FilesystemLineColumn::Line => wrap_name_ref("line"),
        FilesystemLineColumn::Span => constants::SPAN,
        FilesystemLineColumn::Text => constants::TEXT,
    }
}
