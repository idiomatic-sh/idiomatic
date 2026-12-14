//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::DefinesColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("defines");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        DefinesColumn::Id => constants::ID,
        DefinesColumn::Kind => constants::KIND,
        DefinesColumn::Refinement => constants::REFINEMENT,
        DefinesColumn::Name => constants::NAME,
        DefinesColumn::Owner => constants::OWNER,
        DefinesColumn::File => constants::FILE,
        DefinesColumn::Span => constants::SPAN,
    }
}
