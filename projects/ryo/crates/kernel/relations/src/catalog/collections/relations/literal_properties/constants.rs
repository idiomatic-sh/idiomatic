//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::LiteralPropertiesColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("literal-properties");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        LiteralPropertiesColumn::Id => constants::ID,
        LiteralPropertiesColumn::Kind => constants::KIND,
        LiteralPropertiesColumn::Zero => wrap_name_ref("zero"),
        LiteralPropertiesColumn::Empty => wrap_name_ref("empty"),
        LiteralPropertiesColumn::Boolean => constants::BOOLEAN,
        LiteralPropertiesColumn::File => constants::FILE,
        LiteralPropertiesColumn::Span => constants::SPAN,
    }
}
