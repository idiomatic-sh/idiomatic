//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::ExpressionTypeColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("expression-type");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        ExpressionTypeColumn::Id => constants::ID,
        ExpressionTypeColumn::Resolution => wrap_name_ref("resolution"),
        ExpressionTypeColumn::Type => wrap_name_ref("type"),
        ExpressionTypeColumn::File => constants::FILE,
        ExpressionTypeColumn::Span => constants::SPAN,
    }
}
