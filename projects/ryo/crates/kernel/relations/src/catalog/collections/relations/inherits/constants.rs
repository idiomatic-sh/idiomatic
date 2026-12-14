//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::InheritsColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("inherits");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: InheritsColumn) -> NameRef<'static> {
    match column {
        InheritsColumn::Occurrence => constants::OCCURRENCE,
        InheritsColumn::Declaration => constants::DECLARATION,
        InheritsColumn::Target => constants::TARGET,
        InheritsColumn::File => constants::FILE,
        InheritsColumn::Span => constants::SPAN,
    }
}
