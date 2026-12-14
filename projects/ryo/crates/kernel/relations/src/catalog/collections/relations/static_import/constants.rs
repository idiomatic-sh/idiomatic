//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::StaticImportColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("static-import");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: StaticImportColumn) -> NameRef<'static> {
    match column {
        StaticImportColumn::Occurrence => constants::OCCURRENCE,
        StaticImportColumn::Owner => constants::OWNER,
        StaticImportColumn::Binding => constants::BINDING,
        StaticImportColumn::Target => constants::TARGET,
        StaticImportColumn::File => constants::FILE,
        StaticImportColumn::Span => constants::SPAN,
    }
}
