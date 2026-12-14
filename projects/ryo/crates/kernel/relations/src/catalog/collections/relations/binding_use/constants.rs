//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::BindingUseColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("binding-use");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        BindingUseColumn::Reference => constants::REFERENCE,
        BindingUseColumn::Binding => constants::BINDING,
        BindingUseColumn::Scope => constants::SCOPE,
        BindingUseColumn::Phase => constants::PHASE,
        BindingUseColumn::Context => constants::CONTEXT,
        BindingUseColumn::Certainty => wrap_name_ref("certainty"),
        BindingUseColumn::File => constants::FILE,
        BindingUseColumn::Span => constants::SPAN,
    }
}
