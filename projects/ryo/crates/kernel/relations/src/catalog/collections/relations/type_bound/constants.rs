//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::TypeBoundColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("type-bound");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        TypeBoundColumn::Occurrence => constants::OCCURRENCE,
        TypeBoundColumn::Owner => constants::OWNER,
        TypeBoundColumn::Param => wrap_name_ref("param"),
        TypeBoundColumn::Bound => wrap_name_ref("bound"),
        TypeBoundColumn::File => constants::FILE,
        TypeBoundColumn::Span => constants::SPAN,
    }
}
