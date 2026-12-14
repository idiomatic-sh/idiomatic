//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::DecoratesColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("decorates");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        DecoratesColumn::Occurrence => constants::OCCURRENCE,
        DecoratesColumn::Declaration => constants::DECLARATION,
        DecoratesColumn::Ordinal => constants::ORDINAL,
        DecoratesColumn::Target => constants::TARGET,
        DecoratesColumn::Arguments => wrap_name_ref("arguments"),
        DecoratesColumn::File => constants::FILE,
        DecoratesColumn::Span => constants::SPAN,
    }
}
