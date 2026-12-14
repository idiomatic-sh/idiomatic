//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::BindingShadowColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("binding-shadow");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        BindingShadowColumn::Binding => constants::BINDING,
        BindingShadowColumn::Previous => wrap_name_ref("previous"),
        BindingShadowColumn::Scope => constants::SCOPE,
        BindingShadowColumn::PreviousScope => wrap_name_ref("previous-scope"),
        BindingShadowColumn::Phase => constants::PHASE,
        BindingShadowColumn::Relationship => wrap_name_ref("relationship"),
        BindingShadowColumn::File => constants::FILE,
    }
}
