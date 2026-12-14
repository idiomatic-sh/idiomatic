//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::ProseColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("prose");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        ProseColumn::Id => constants::ID,
        ProseColumn::Owner => constants::OWNER,
        ProseColumn::Text => constants::TEXT,
        ProseColumn::File => constants::FILE,
        ProseColumn::Span => constants::SPAN,
    }
}
