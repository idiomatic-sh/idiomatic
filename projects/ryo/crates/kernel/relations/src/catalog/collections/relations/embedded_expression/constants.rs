//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::EmbeddedExpressionColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("embedded-expression");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        EmbeddedExpressionColumn::Root => constants::ROOT,
        EmbeddedExpressionColumn::Host => wrap_name_ref("host"),
        EmbeddedExpressionColumn::Context => constants::CONTEXT,
        EmbeddedExpressionColumn::Mapping => constants::MAPPING,
        EmbeddedExpressionColumn::File => constants::FILE,
        EmbeddedExpressionColumn::Span => constants::SPAN,
    }
}
