//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::ImplBlockColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("impl-block");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        ImplBlockColumn::Id => constants::ID,
        ImplBlockColumn::SelfType => wrap_name_ref("self-type"),
        ImplBlockColumn::Kind => constants::KIND,
        ImplBlockColumn::File => constants::FILE,
        ImplBlockColumn::Span => constants::SPAN,
    }
}
