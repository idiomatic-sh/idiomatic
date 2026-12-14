//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::StaticCallColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("static-call");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        StaticCallColumn::Occurrence => constants::OCCURRENCE,
        StaticCallColumn::Owner => constants::OWNER,
        StaticCallColumn::Target => constants::TARGET,
        StaticCallColumn::File => constants::FILE,
        StaticCallColumn::Span => constants::SPAN,
    }
}
