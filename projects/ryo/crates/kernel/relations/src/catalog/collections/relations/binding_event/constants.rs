//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::BindingEventColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("binding-event");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        BindingEventColumn::Occurrence => constants::OCCURRENCE,
        BindingEventColumn::Name => constants::NAME,
        BindingEventColumn::Scope => constants::SCOPE,
        BindingEventColumn::Phase => constants::PHASE,
        BindingEventColumn::Kind => constants::KIND,
        BindingEventColumn::Ordinal => constants::ORDINAL,
        BindingEventColumn::File => constants::FILE,
        BindingEventColumn::Span => constants::SPAN,
        BindingEventColumn::Lexical => constants::LEXICAL,
    }
}
